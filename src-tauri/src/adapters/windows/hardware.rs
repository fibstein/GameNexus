//! Read-only hardware inventory and utilization sampling without drivers or elevation
//! (spec Rev 2.1, MON-01). Missing values are `None`, never zero.

use super::registry::{Hive, read_dword, read_string};
use serde::Serialize;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIDevice, IDXGIFactory1,
};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformation, GlobalMemoryStatusEx, MEMORYSTATUSEX, RelationProcessorCore,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
};
use windows::core::{Interface, w};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareInventory {
    pub cpu_name: Option<String>,
    pub cpu_physical_cores: Option<u32>,
    pub cpu_logical_processors: Option<u32>,
    pub ram_total_bytes: Option<u64>,
    pub os: OsInfo,
    pub gpus: Vec<GpuAdapter>,
    pub errors: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OsInfo {
    /// `ProductName` is reported as "Windows 10" on Windows 11 by the registry; use the build.
    pub product_name: Option<String>,
    pub display_version: Option<String>,
    pub build: Option<u32>,
    pub ubr: Option<u32>,
    pub is_windows_11_or_later: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuAdapter {
    pub description: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub dedicated_video_memory_bytes: u64,
    pub shared_system_memory_bytes: u64,
    pub is_software: bool,
    /// User-mode driver version from DXGI, formatted a.b.c.d; `None` if unavailable.
    pub driver_version: Option<String>,
}

pub fn inventory() -> HardwareInventory {
    let mut errors = Vec::new();
    let gpus = match gpu_adapters() {
        Ok(g) => g,
        Err(e) => {
            errors.push(format!("DXGI enumeration failed: {e}"));
            Vec::new()
        }
    };
    let build = read_string(
        Hive::LocalMachine,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .and_then(|s| s.parse().ok());
    HardwareInventory {
        cpu_name: read_string(
            Hive::LocalMachine,
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
        )
        .map(|s| s.trim().to_owned()),
        cpu_physical_cores: physical_core_count(),
        cpu_logical_processors: std::thread::available_parallelism()
            .ok()
            .map(|n| n.get() as u32),
        ram_total_bytes: total_ram(),
        os: OsInfo {
            product_name: read_string(
                Hive::LocalMachine,
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
                "ProductName",
            ),
            display_version: read_string(
                Hive::LocalMachine,
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
                "DisplayVersion",
            ),
            build,
            ubr: read_dword(
                Hive::LocalMachine,
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
                "UBR",
            ),
            is_windows_11_or_later: build.map(|b| b >= 22000),
        },
        gpus,
        errors,
    }
}

fn total_ram() -> Option<u64> {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        GlobalMemoryStatusEx(&mut status)
            .ok()
            .map(|_| status.ullTotalPhys)
    }
}

/// Counts `RelationProcessorCore` entries. Note: limited to the calling processor group
/// (systems with > 64 logical processors are not covered by this API).
fn physical_core_count() -> Option<u32> {
    let mut len = 0u32;
    unsafe {
        let _ = GetLogicalProcessorInformation(None, &mut len);
        let item = std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
        if len == 0 {
            return None;
        }
        let mut buf =
            vec![SYSTEM_LOGICAL_PROCESSOR_INFORMATION::default(); (len as usize).div_ceil(item)];
        GetLogicalProcessorInformation(Some(buf.as_mut_ptr()), &mut len).ok()?;
        let count = buf[..len as usize / item]
            .iter()
            .filter(|i| i.Relationship == RelationProcessorCore)
            .count();
        Some(count as u32)
    }
}

fn gpu_adapters() -> windows::core::Result<Vec<GpuAdapter>> {
    let mut out = Vec::new();
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut index = 0;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            let desc = adapter.GetDesc1()?;
            let driver_version = adapter
                .CheckInterfaceSupport(&IDXGIDevice::IID)
                .ok()
                .map(|v| {
                    let v = v as u64;
                    format!(
                        "{}.{}.{}.{}",
                        v >> 48,
                        (v >> 32) & 0xFFFF,
                        (v >> 16) & 0xFFFF,
                        v & 0xFFFF
                    )
                });
            out.push(GpuAdapter {
                description: super::wide_to_string(&desc.Description),
                vendor_id: desc.VendorId,
                device_id: desc.DeviceId,
                dedicated_video_memory_bytes: desc.DedicatedVideoMemory as u64,
                shared_system_memory_bytes: desc.SharedSystemMemory as u64,
                is_software: desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0,
                driver_version,
            });
        }
    }
    Ok(out)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UtilizationSample {
    pub interval_ms: u64,
    /// `\Processor Information(_Total)\% Processor Utility` (the counter Task Manager uses;
    /// can exceed 100 on boosting CPUs, reported raw).
    pub cpu_utility_percent: Option<f64>,
    /// Max over GPU 3D engine instances of `\GPU Engine(*engtype_3D)\Utilization Percentage`.
    pub gpu_3d_max_engine_percent: Option<f64>,
    pub errors: Vec<String>,
}

struct Query(PDH_HQUERY);

impl Drop for Query {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.0);
        }
    }
}

/// Collects two PDH samples `interval` apart. English counter names are used so it works on
/// localized (e.g. Turkish) Windows.
pub fn sample_utilization(interval: std::time::Duration) -> UtilizationSample {
    let mut errors = Vec::new();
    let mut sample = UtilizationSample {
        interval_ms: interval.as_millis() as u64,
        cpu_utility_percent: None,
        gpu_3d_max_engine_percent: None,
        errors: vec![],
    };
    unsafe {
        let mut raw = PDH_HQUERY::default();
        let status = PdhOpenQueryW(None, 0, &mut raw);
        if status != 0 {
            sample
                .errors
                .push(format!("PdhOpenQueryW failed: 0x{status:08X}"));
            return sample;
        }
        let query = Query(raw);
        let mut cpu = PDH_HCOUNTER::default();
        let mut gpu = PDH_HCOUNTER::default();
        let cpu_ok = PdhAddEnglishCounterW(
            query.0,
            w!("\\Processor Information(_Total)\\% Processor Utility"),
            0,
            &mut cpu,
        ) == 0;
        let gpu_ok = PdhAddEnglishCounterW(
            query.0,
            w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"),
            0,
            &mut gpu,
        ) == 0;
        if !cpu_ok {
            errors.push("CPU utility counter unavailable".into());
        }
        if !gpu_ok {
            errors.push("GPU Engine counter unavailable".into());
        }
        PdhCollectQueryData(query.0);
        std::thread::sleep(interval);
        let status = PdhCollectQueryData(query.0);
        if status != 0 {
            errors.push(format!("PdhCollectQueryData failed: 0x{status:08X}"));
        } else {
            if cpu_ok {
                let mut value = PDH_FMT_COUNTERVALUE::default();
                if PdhGetFormattedCounterValue(cpu, PDH_FMT_DOUBLE, None, &mut value) == 0 {
                    sample.cpu_utility_percent = Some(value.Anonymous.doubleValue);
                }
            }
            if gpu_ok {
                sample.gpu_3d_max_engine_percent = counter_array_max(gpu, &mut errors);
            }
        }
    }
    sample.errors = errors;
    sample
}

unsafe fn counter_array_max(counter: PDH_HCOUNTER, errors: &mut Vec<String>) -> Option<f64> {
    let mut bytes = 0u32;
    let mut count = 0u32;
    unsafe {
        let status =
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
        if status != PDH_MORE_DATA {
            errors.push(format!(
                "GPU counter array size query returned 0x{status:08X}"
            ));
            return None;
        }
        let item = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        let mut buf = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); (bytes as usize).div_ceil(item)];
        let status = PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut bytes,
            &mut count,
            Some(buf.as_mut_ptr()),
        );
        if status != 0 {
            errors.push(format!("GPU counter array read failed: 0x{status:08X}"));
            return None;
        }
        buf[..count as usize]
            .iter()
            .map(|i| i.FmtValue.Anonymous.doubleValue)
            .filter(|v| v.is_finite())
            .reduce(f64::max)
    }
}

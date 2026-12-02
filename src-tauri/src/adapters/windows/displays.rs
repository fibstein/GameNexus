//! Read-only monitor enumeration (DSP-01): QueryDisplayConfig for identity and exact refresh
//! rate, EnumDisplayMonitors/GetMonitorInfoW for bounds, GetDpiForMonitor for effective DPI.
//! No display setting is ever written.

use serde::Serialize;
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::BOOL;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    /// GDI device name, e.g. `\\.\DISPLAY1` (not stable across reboots/hotplug).
    pub gdi_device_name: String,
    /// Monitor device interface path from QueryDisplayConfig (stable identity candidate).
    pub device_path: Option<String>,
    pub friendly_name: Option<String>,
    pub is_primary: bool,
    /// Desktop coordinates; may be negative for monitors left of / above the primary.
    pub bounds: Rect,
    pub work_area: Rect,
    pub effective_dpi: Option<u32>,
    pub refresh_rate_hz: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

struct PathDetails {
    gdi_device_name: String,
    device_path: String,
    friendly_name: String,
    refresh_rate_hz: Option<f64>,
}

pub fn enumerate() -> Result<Vec<MonitorInfo>, String> {
    let paths = active_paths().unwrap_or_default();
    let mut monitors: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let ok = EnumDisplayMonitors(
            None,
            None,
            Some(monitor_callback),
            LPARAM(&mut monitors as *mut Vec<MonitorInfo> as isize),
        );
        if !ok.as_bool() {
            return Err("EnumDisplayMonitors failed".into());
        }
    }
    for m in &mut monitors {
        if let Some(p) = paths
            .iter()
            .find(|p| p.gdi_device_name.eq_ignore_ascii_case(&m.gdi_device_name))
        {
            m.device_path = Some(p.device_path.clone()).filter(|s| !s.is_empty());
            m.friendly_name = Some(p.friendly_name.clone()).filter(|s| !s.is_empty());
            m.refresh_rate_hz = p.refresh_rate_hz;
        }
    }
    Ok(monitors)
}

unsafe extern "system" fn monitor_callback(
    hmon: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> BOOL {
    unsafe {
        let monitors = &mut *(data.0 as *mut Vec<MonitorInfo>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut MONITORINFO).as_bool() {
            let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
            let effective_dpi = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)
                .ok()
                .map(|_| dpi_x);
            monitors.push(MonitorInfo {
                gdi_device_name: super::wide_to_string(&info.szDevice),
                device_path: None,
                friendly_name: None,
                is_primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                bounds: info.monitorInfo.rcMonitor.into(),
                work_area: info.monitorInfo.rcWork.into(),
                effective_dpi,
                refresh_rate_hz: None,
            });
        }
        BOOL::from(true)
    }
}

fn active_paths() -> Option<Vec<PathDetails>> {
    unsafe {
        let (mut n_paths, mut n_modes) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n_paths, &mut n_modes)
            != ERROR_SUCCESS
        {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); n_paths as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); n_modes as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut n_paths,
            paths.as_mut_ptr(),
            &mut n_modes,
            modes.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        paths.truncate(n_paths as usize);
        Some(
            paths
                .iter()
                .map(|path| {
                    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                            size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                            adapterId: path.sourceInfo.adapterId,
                            id: path.sourceInfo.id,
                        },
                        ..Default::default()
                    };
                    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                            size: std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                            adapterId: path.targetInfo.adapterId,
                            id: path.targetInfo.id,
                        },
                        ..Default::default()
                    };
                    let source_ok =
                        DisplayConfigGetDeviceInfo(&mut source.header) == ERROR_SUCCESS.0 as i32;
                    let target_ok =
                        DisplayConfigGetDeviceInfo(&mut target.header) == ERROR_SUCCESS.0 as i32;
                    let rate = path.targetInfo.refreshRate;
                    PathDetails {
                        gdi_device_name: if source_ok {
                            super::wide_to_string(&source.viewGdiDeviceName)
                        } else {
                            String::new()
                        },
                        device_path: if target_ok {
                            super::wide_to_string(&target.monitorDevicePath)
                        } else {
                            String::new()
                        },
                        friendly_name: if target_ok {
                            super::wide_to_string(&target.monitorFriendlyDeviceName)
                        } else {
                            String::new()
                        },
                        refresh_rate_hz: (rate.Denominator != 0)
                            .then(|| rate.Numerator as f64 / rate.Denominator as f64),
                    }
                })
                .collect(),
        )
    }
}

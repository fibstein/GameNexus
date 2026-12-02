//! Process snapshot via Toolhelp32 + `PROCESS_QUERY_LIMITED_INFORMATION` (no elevation needed).

use crate::modules::sessions::tracker::ProcessIdentity;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::core::PWSTR;

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn snapshot() -> windows::core::Result<Vec<ProcessIdentity>> {
    let mut out = Vec::new();
    unsafe {
        let snap = OwnedHandle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?);
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        Process32FirstW(snap.0, &mut entry)?;
        loop {
            let pid = entry.th32ProcessID;
            if pid != 0 {
                let (exe_path, created_at) = query_details(pid);
                out.push(ProcessIdentity {
                    pid,
                    exe_name: super::wide_to_string(&entry.szExeFile),
                    exe_path,
                    created_at,
                });
            }
            if Process32NextW(snap.0, &mut entry).is_err() {
                break;
            }
        }
    }
    Ok(out)
}

fn query_details(pid: u32) -> (Option<String>, Option<u64>) {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (None, None);
        };
        let handle = OwnedHandle(handle);
        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let created_at =
            GetProcessTimes(handle.0, &mut created, &mut exited, &mut kernel, &mut user)
                .ok()
                .map(|_| ((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64);
        let mut buf = [0u16; 32768];
        let mut len = buf.len() as u32;
        let exe_path = QueryFullProcessImageNameW(
            handle.0,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .ok()
        .map(|_| String::from_utf16_lossy(&buf[..len as usize]));
        (exe_path, created_at)
    }
}

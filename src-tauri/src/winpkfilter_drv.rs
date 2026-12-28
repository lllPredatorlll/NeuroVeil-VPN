//! Direct user-mode FFI bindings to the Windows Packet Filter (WinpkFilter / `ndisrd.sys`) driver.
//! Talks directly to `\\.\NDISRD` via `CreateFileW` + `DeviceIoControl` with zero external DLLs.

#[cfg(target_os = "windows")]
use std::ffi::c_void;
#[cfg(target_os = "windows")]
use std::mem::{size_of, zeroed};
#[cfg(target_os = "windows")]
use std::ptr::{null, null_mut};

pub const ADAPTER_LIST_SIZE: usize = 32;
pub const ADAPTER_NAME_SIZE: usize = 256;
pub const ETHER_ADDR_LENGTH: usize = 6;
pub const MAX_ETHER_FRAME: usize = 1514;

/// Adapter mode flags (`ADAPTER_MODE.dwFlags`)
pub const MSTCP_FLAG_SENT_TUNNEL: u32 = 0x0000_0001;

/// Packet direction flags (`INTERMEDIATE_BUFFER.dw_device_flags`)
pub const PACKET_FLAG_ON_SEND: u32 = 0x0000_0001;

/// WinpkFilter IOCTL codes: `CTL_CODE(0x8300, fn, METHOD_BUFFERED, FILE_ANY_ACCESS)`
const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}

pub const FILE_DEVICE_NDISRD: u32 = 0x0000_8300;
pub const NDISRD_IOCTL_INDEX: u32 = 0x830;
pub const IOCTL_NDISRD_GET_VERSION: u32 = ctl_code(FILE_DEVICE_NDISRD, NDISRD_IOCTL_INDEX, 0, 0);
pub const IOCTL_NDISRD_GET_TCPIP_INTERFACES: u32 = ctl_code(FILE_DEVICE_NDISRD, NDISRD_IOCTL_INDEX + 1, 0, 0);
pub const IOCTL_NDISRD_SEND_PACKET_TO_ADAPTER: u32 = ctl_code(FILE_DEVICE_NDISRD, NDISRD_IOCTL_INDEX + 2, 0, 0);
pub const IOCTL_NDISRD_SEND_PACKET_TO_MSTCP: u32 = ctl_code(FILE_DEVICE_NDISRD, NDISRD_IOCTL_INDEX + 3, 0, 0);
pub const IOCTL_NDISRD_READ_PACKET: u32 = ctl_code(FILE_DEVICE_NDISRD, NDISRD_IOCTL_INDEX + 4, 0, 0);
pub const IOCTL_NDISRD_SET_ADAPTER_MODE: u32 = ctl_code(FILE_DEVICE_NDISRD, NDISRD_IOCTL_INDEX + 5, 0, 0);
pub const IOCTL_NDISRD_FLUSH_ADAPTER_PACKET_QUEUE: u32 = ctl_code(FILE_DEVICE_NDISRD, NDISRD_IOCTL_INDEX + 6, 0, 0);
pub const IOCTL_NDISRD_SET_PACKET_EVENT: u32 = ctl_code(FILE_DEVICE_NDISRD, NDISRD_IOCTL_INDEX + 7, 0, 0);

#[repr(C, packed(1))]
#[derive(Clone, Copy)]
pub struct TcpAdapterList {
    pub adapter_count: u32,
    pub adapter_name_list: [[u8; ADAPTER_NAME_SIZE]; ADAPTER_LIST_SIZE],
    pub adapter_handle: [usize; ADAPTER_LIST_SIZE],
    pub adapter_medium_list: [u32; ADAPTER_LIST_SIZE],
    pub current_address: [[u8; ETHER_ADDR_LENGTH]; ADAPTER_LIST_SIZE],
    pub mtu: [u16; ADAPTER_LIST_SIZE],
}

/// Exact `#[repr(C)]` (8-byte aligned) layout of `TCP_AdapterList` (8840 bytes on x64).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TcpAdapterListAligned {
    pub adapter_count: u32,
    pub adapter_name_list: [[u8; ADAPTER_NAME_SIZE]; ADAPTER_LIST_SIZE],
    pub adapter_handle: [usize; ADAPTER_LIST_SIZE],
    pub adapter_medium_list: [u32; ADAPTER_LIST_SIZE],
    pub current_address: [[u8; ETHER_ADDR_LENGTH]; ADAPTER_LIST_SIZE],
    pub mtu: [u16; ADAPTER_LIST_SIZE],
}

#[repr(C, packed(1))]
#[derive(Clone, Copy)]
pub struct AdapterMode {
    pub adapter_handle: usize,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AdapterModeAligned {
    pub adapter_handle: usize,
    pub flags: u32,
}

#[repr(C, packed(1))]
#[derive(Clone, Copy)]
pub struct AdapterEvent {
    pub adapter_handle: usize,
    pub event_handle: usize,
}

/// Verified x64 layout: `m_qLink` (`LIST_ENTRY` = 16 bytes on x64) + 9 `u32` fields (36 bytes)
/// + `m_IBuffer[1514]` = `0x34 + 1514 = 0x61E` (1566 bytes).
#[repr(C, packed(1))]
#[derive(Clone, Copy)]
pub struct IntermediateBuffer {
    pub q_link: [usize; 2],
    pub device_flags: u32,
    pub length: u32,
    pub flags: u32,
    pub vlan_8021q: u32,
    pub filter_id: u32,
    pub reserved: [u32; 4],
    pub ibuffer: [u8; MAX_ETHER_FRAME],
}

impl Default for IntermediateBuffer {
    fn default() -> Self {
        Self {
            q_link: [0; 2],
            device_flags: 0,
            length: 0,
            flags: 0,
            vlan_8021q: 0,
            filter_id: 0,
            reserved: [0; 4],
            ibuffer: [0u8; MAX_ETHER_FRAME],
        }
    }
}

#[repr(C, packed(1))]
#[derive(Clone, Copy)]
pub struct EthRequest {
    pub adapter_handle: usize,
    pub eth_packet: *mut IntermediateBuffer,
}

#[derive(Debug, Clone)]
pub struct AdapterInfo {
    pub handle: usize,
    pub name: String,
    pub mac: [u8; ETHER_ADDR_LENGTH],
    pub mtu: u16,
    pub medium: u32,
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;

    pub const GENERIC_READ: u32 = 0x8000_0000;
    pub const GENERIC_WRITE: u32 = 0x4000_0000;
    pub const FILE_SHARE_READ: u32 = 0x0000_0001;
    pub const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    pub const OPEN_EXISTING: u32 = 3;
    pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
    pub const INVALID_HANDLE_VALUE: isize = -1;
    pub const WAIT_OBJECT_0: u32 = 0x0000_0000;
    pub const WAIT_TIMEOUT: u32 = 0x0000_0102;
    pub const WAIT_FAILED: u32 = 0xFFFF_FFFF;

    #[link(name = "kernel32")]
    extern "system" {
        pub fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: u32,
            dw_share_mode: u32,
            lp_security_attributes: *mut c_void,
            dw_creation_disposition: u32,
            dw_flags_and_attributes: u32,
            h_template_file: *mut c_void,
        ) -> *mut c_void;

        pub fn DeviceIoControl(
            h_device: *mut c_void,
            dw_io_control_code: u32,
            lp_in_buffer: *const c_void,
            n_in_buffer_size: u32,
            lp_out_buffer: *mut c_void,
            n_out_buffer_size: u32,
            lp_bytes_returned: *mut u32,
            lp_overlapped: *mut c_void,
        ) -> i32;

        pub fn CreateEventW(
            lp_event_attributes: *mut c_void,
            b_manual_reset: i32,
            b_initial_state: i32,
            lp_name: *const u16,
        ) -> *mut c_void;

        pub fn ResetEvent(h_event: *mut c_void) -> i32;

        pub fn WaitForMultipleObjects(
            n_count: u32,
            lp_handles: *const *mut c_void,
            b_wait_all: i32,
            dw_milliseconds: u32,
        ) -> u32;

        pub fn CloseHandle(h_object: *mut c_void) -> i32;

        pub fn GetLastError() -> u32;
    }
}

#[cfg(target_os = "windows")]
pub struct NdisDriver {
    handle: *mut c_void,
    shared_handle: std::sync::Arc<std::sync::RwLock<usize>>,
    active_adapters: Vec<usize>,
    events: Vec<(usize, *mut c_void)>,
}

// SAFETY: The Win32 driver handle & event handles are thread-safe kernel objects
// and only mutated cleanly via owned lifecycle in our packet thread / Drop.
#[cfg(target_os = "windows")]
unsafe impl Send for NdisDriver {}
#[cfg(target_os = "windows")]
unsafe impl Sync for NdisDriver {}

#[cfg(target_os = "windows")]
impl NdisDriver {
    pub fn open() -> Result<Self, String> {
        let device_path: Vec<u16> = r"\\.\NDISRD".encode_utf16().chain(Some(0)).collect();
        let handle = unsafe {
            win32::CreateFileW(
                device_path.as_ptr(),
                win32::GENERIC_READ | win32::GENERIC_WRITE,
                win32::FILE_SHARE_READ | win32::FILE_SHARE_WRITE,
                null_mut(),
                win32::OPEN_EXISTING,
                win32::FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if handle.is_null() || handle as isize == win32::INVALID_HANDLE_VALUE {
            let err = unsafe { win32::GetLastError() };
            let msg = match err {
                2 => "Драйвер WinpkFilter (\\\\.\\NDISRD) не найден или служба ndisrd не запущена.".to_string(),
                5 => "Нет доступа к драйверу WinpkFilter (\\\\.\\NDISRD). Запустите NeuroVeil от имени администратора.".to_string(),
                _ => format!("Не удалось открыть драйвер \\\\.\\NDISRD (код Win32: {}).", err),
            };
            return Err(msg);
        }

        Ok(Self {
            handle,
            shared_handle: std::sync::Arc::new(std::sync::RwLock::new(handle as usize)),
            active_adapters: Vec::new(),
            events: Vec::new(),
        })
    }

    pub fn get_version(&self) -> Result<u32, String> {
        let in_val: u32 = 0xFFFF_FFFF;
        let mut out_val: u32 = 0;
        let mut returned: u32 = 0;
        let ok = unsafe {
            win32::DeviceIoControl(
                self.handle,
                IOCTL_NDISRD_GET_VERSION,
                &in_val as *const u32 as *const c_void,
                size_of::<u32>() as u32,
                &mut out_val as *mut u32 as *mut c_void,
                size_of::<u32>() as u32,
                &mut returned,
                null_mut(),
            )
        };
        if ok == 0 {
            let err = unsafe { win32::GetLastError() };
            return Err(format!("IOCTL_NDISRD_GET_VERSION завершился ошибкой (код: {}).", err));
        }
        Ok(out_val)
    }

    pub fn get_adapters(&self) -> Result<Vec<AdapterInfo>, String> {
        // WinpkFilter requires passing the adapter list buffer as BOTH input and output
        // on METHOD_BUFFERED IOCTL_NDISRD_GET_TCPIP_INTERFACES.
        let mut list: TcpAdapterList = unsafe { zeroed() };
        let mut returned: u32 = 0;
        let ok = unsafe {
            win32::DeviceIoControl(
                self.handle,
                IOCTL_NDISRD_GET_TCPIP_INTERFACES,
                &mut list as *mut TcpAdapterList as *const c_void,
                size_of::<TcpAdapterList>() as u32,
                &mut list as *mut TcpAdapterList as *mut c_void,
                size_of::<TcpAdapterList>() as u32,
                &mut returned,
                null_mut(),
            )
        };
        if ok != 0 {
            let count = (list.adapter_count as usize).min(ADAPTER_LIST_SIZE);
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let raw_name = &list.adapter_name_list[i];
                let end = raw_name.iter().position(|&b| b == 0).unwrap_or(raw_name.len());
                let name = String::from_utf8_lossy(&raw_name[..end]).to_string();
                out.push(AdapterInfo {
                    handle: list.adapter_handle[i],
                    name,
                    mac: list.current_address[i],
                    mtu: list.mtu[i],
                    medium: list.adapter_medium_list[i],
                });
            }
            return Ok(out);
        }

        let err_packed = unsafe { win32::GetLastError() };

        // Fallback: naturally aligned MSVC x64 layout (8840 bytes) in case the installed
        // ndisrd.sys build expects default struct packing.
        if err_packed == 87 {
            let mut list_aligned: TcpAdapterListAligned = unsafe { zeroed() };
            let mut ret_aligned: u32 = 0;
            let ok2 = unsafe {
                win32::DeviceIoControl(
                    self.handle,
                    IOCTL_NDISRD_GET_TCPIP_INTERFACES,
                    &mut list_aligned as *mut TcpAdapterListAligned as *const c_void,
                    size_of::<TcpAdapterListAligned>() as u32,
                    &mut list_aligned as *mut TcpAdapterListAligned as *mut c_void,
                    size_of::<TcpAdapterListAligned>() as u32,
                    &mut ret_aligned,
                    null_mut(),
                )
            };
            if ok2 != 0 {
                let count = (list_aligned.adapter_count as usize).min(ADAPTER_LIST_SIZE);
                let mut out = Vec::with_capacity(count);
                for i in 0..count {
                    let raw_name = &list_aligned.adapter_name_list[i];
                    let end = raw_name.iter().position(|&b| b == 0).unwrap_or(raw_name.len());
                    let name = String::from_utf8_lossy(&raw_name[..end]).to_string();
                    out.push(AdapterInfo {
                        handle: list_aligned.adapter_handle[i],
                        name,
                        mac: list_aligned.current_address[i],
                        mtu: list_aligned.mtu[i],
                        medium: list_aligned.adapter_medium_list[i],
                    });
                }
                return Ok(out);
            }
            let err_aligned = unsafe { win32::GetLastError() };
            return Err(format!(
                "IOCTL_NDISRD_GET_TCPIP_INTERFACES завершился ошибкой (packed 8836: {}, aligned 8840: {}).",
                err_packed, err_aligned
            ));
        }

        Err(format!(
            "IOCTL_NDISRD_GET_TCPIP_INTERFACES завершился ошибкой (код: {}).",
            err_packed
        ))
    }

    pub fn set_adapter_mode(&mut self, adapter_handle: usize, flags: u32) -> Result<(), String> {
        let mode = AdapterMode {
            adapter_handle,
            flags,
        };
        let mut returned: u32 = 0;
        let mut ok = unsafe {
            win32::DeviceIoControl(
                self.handle,
                IOCTL_NDISRD_SET_ADAPTER_MODE,
                &mode as *const AdapterMode as *const c_void,
                size_of::<AdapterMode>() as u32,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            )
        };
        if ok == 0 && unsafe { win32::GetLastError() } == 87 {
            let mode_aligned = AdapterModeAligned {
                adapter_handle,
                flags,
            };
            ok = unsafe {
                win32::DeviceIoControl(
                    self.handle,
                    IOCTL_NDISRD_SET_ADAPTER_MODE,
                    &mode_aligned as *const AdapterModeAligned as *const c_void,
                    size_of::<AdapterModeAligned>() as u32,
                    null_mut(),
                    0,
                    &mut returned,
                    null_mut(),
                )
            };
        }
        if ok == 0 {
            let err = unsafe { win32::GetLastError() };
            return Err(format!("IOCTL_NDISRD_SET_ADAPTER_MODE завершился ошибкой (код: {}).", err));
        }
        if flags != 0 {
            if !self.active_adapters.contains(&adapter_handle) {
                self.active_adapters.push(adapter_handle);
            }
        } else {
            self.active_adapters.retain(|&h| h != adapter_handle);
        }
        Ok(())
    }

    pub fn flush_adapter(&self, adapter_handle: usize) {
        let mut returned: u32 = 0;
        unsafe {
            win32::DeviceIoControl(
                self.handle,
                IOCTL_NDISRD_FLUSH_ADAPTER_PACKET_QUEUE,
                &adapter_handle as *const usize as *const c_void,
                size_of::<usize>() as u32,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            );
        }
    }

    pub fn attach_event(&mut self, adapter_handle: usize) -> Result<usize, String> {
        // Manual-reset event, initially non-signaled
        let ev = unsafe { win32::CreateEventW(null_mut(), 1, 0, null()) };
        if ev.is_null() {
            let err = unsafe { win32::GetLastError() };
            return Err(format!("CreateEventW завершился ошибкой (код: {}).", err));
        }
        let req = AdapterEvent {
            adapter_handle,
            event_handle: ev as usize,
        };
        let mut returned: u32 = 0;
        let ok = unsafe {
            win32::DeviceIoControl(
                self.handle,
                IOCTL_NDISRD_SET_PACKET_EVENT,
                &req as *const AdapterEvent as *const c_void,
                size_of::<AdapterEvent>() as u32,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            )
        };
        if ok == 0 {
            let err = unsafe { win32::GetLastError() };
            unsafe {
                win32::CloseHandle(ev);
            }
            return Err(format!("IOCTL_NDISRD_SET_PACKET_EVENT завершился ошибкой (код: {}).", err));
        }
        self.events.push((adapter_handle, ev));
        Ok(ev as usize)
    }

    pub fn reset_event(ev: usize) {
        if ev != 0 {
            unsafe {
                win32::ResetEvent(ev as *mut c_void);
            }
        }
    }

    pub fn wait_events(events: &[usize], timeout_ms: u32) -> Option<usize> {
        if events.is_empty() {
            return None;
        }
        let raw: Vec<*mut c_void> = events.iter().map(|&h| h as *mut c_void).collect();
        let res = unsafe {
            win32::WaitForMultipleObjects(raw.len() as u32, raw.as_ptr(), 0, timeout_ms)
        };
        if res == win32::WAIT_TIMEOUT || res == win32::WAIT_FAILED {
            None
        } else {
            let idx = (res.wrapping_sub(win32::WAIT_OBJECT_0)) as usize;
            if idx < events.len() {
                Some(idx)
            } else {
                None
            }
        }
    }

    pub fn read_packet(&self, adapter_handle: usize, buf: &mut IntermediateBuffer) -> bool {
        let mut req = EthRequest {
            adapter_handle,
            eth_packet: buf as *mut IntermediateBuffer,
        };
        let mut returned: u32 = 0;
        let ok = unsafe {
            win32::DeviceIoControl(
                self.handle,
                IOCTL_NDISRD_READ_PACKET,
                &mut req as *mut EthRequest as *const c_void,
                size_of::<EthRequest>() as u32,
                &mut req as *mut EthRequest as *mut c_void,
                size_of::<EthRequest>() as u32,
                &mut returned,
                null_mut(),
            )
        };
        ok != 0
    }

    pub fn send_to_adapter(&self, adapter_handle: usize, buf: &mut IntermediateBuffer) -> bool {
        let req = EthRequest {
            adapter_handle,
            eth_packet: buf as *mut IntermediateBuffer,
        };
        let mut returned: u32 = 0;
        let ok = unsafe {
            win32::DeviceIoControl(
                self.handle,
                IOCTL_NDISRD_SEND_PACKET_TO_ADAPTER,
                &req as *const EthRequest as *const c_void,
                size_of::<EthRequest>() as u32,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            )
        };
        ok != 0
    }

    pub fn send_to_mstcp(&self, adapter_handle: usize, buf: &mut IntermediateBuffer) -> bool {
        let req = EthRequest {
            adapter_handle,
            eth_packet: buf as *mut IntermediateBuffer,
        };
        let mut returned: u32 = 0;
        let ok = unsafe {
            win32::DeviceIoControl(
                self.handle,
                IOCTL_NDISRD_SEND_PACKET_TO_MSTCP,
                &req as *const EthRequest as *const c_void,
                size_of::<EthRequest>() as u32,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            )
        };
        ok != 0
    }

    /// Always restore pass-through mode (`flags = 0`) on every adapter before closing,
    /// ensuring Windows never loses connectivity when the engine stops.
    pub fn reset_all_modes(&mut self) {
        let handles: Vec<usize> = std::mem::take(&mut self.active_adapters);
        for h in handles {
            let mode = AdapterMode {
                adapter_handle: h,
                flags: 0,
            };
            let mut returned: u32 = 0;
            let ok = unsafe {
                win32::DeviceIoControl(
                    self.handle,
                    IOCTL_NDISRD_SET_ADAPTER_MODE,
                    &mode as *const AdapterMode as *const c_void,
                    size_of::<AdapterMode>() as u32,
                    null_mut(),
                    0,
                    &mut returned,
                    null_mut(),
                )
            };
            if ok == 0 && unsafe { win32::GetLastError() } == 87 {
                let mode_aligned = AdapterModeAligned {
                    adapter_handle: h,
                    flags: 0,
                };
                unsafe {
                    win32::DeviceIoControl(
                        self.handle,
                        IOCTL_NDISRD_SET_ADAPTER_MODE,
                        &mode_aligned as *const AdapterModeAligned as *const c_void,
                        size_of::<AdapterModeAligned>() as u32,
                        null_mut(),
                        0,
                        &mut returned,
                        null_mut(),
                    );
                }
            }
            self.flush_adapter(h);
        }
    }

    pub fn clone_tx_handle(&self) -> NdisTxHandle {
        NdisTxHandle {
            shared_handle: self.shared_handle.clone(),
        }
    }
}

/// Thread-safe view of the driver handle for UDP reply injection from Tokio tasks.
/// Uses an `RwLock<usize>` so `CloseHandle` in `Drop` can never race with `DeviceIoControl`.
#[derive(Clone)]
pub struct NdisTxHandle {
    #[cfg(target_os = "windows")]
    shared_handle: std::sync::Arc<std::sync::RwLock<usize>>,
}

#[cfg(target_os = "windows")]
impl NdisTxHandle {
    pub fn send_to_mstcp(&self, adapter_handle: usize, buf: &mut IntermediateBuffer) -> bool {
        let Ok(guard) = self.shared_handle.read() else {
            return false;
        };
        let raw = *guard;
        if raw == 0 {
            return false;
        }
        let req = EthRequest {
            adapter_handle,
            eth_packet: buf as *mut IntermediateBuffer,
        };
        let mut returned: u32 = 0;
        let ok = unsafe {
            win32::DeviceIoControl(
                raw as *mut c_void,
                IOCTL_NDISRD_SEND_PACKET_TO_MSTCP,
                &req as *const EthRequest as *const c_void,
                size_of::<EthRequest>() as u32,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            )
        };
        ok != 0
    }
}

#[cfg(target_os = "windows")]
impl Drop for NdisDriver {
    fn drop(&mut self) {
        self.reset_all_modes();
        // Deregister packet events in ndisrd.sys for every attached adapter before closing handles,
        // even if `reset_all_modes()` already drained `active_adapters` or init failed partway.
        for (adapter_handle, ev) in self.events.drain(..) {
            if !self.handle.is_null() {
                let req = AdapterEvent {
                    adapter_handle,
                    event_handle: 0,
                };
                let mut returned: u32 = 0;
                unsafe {
                    win32::DeviceIoControl(
                        self.handle,
                        IOCTL_NDISRD_SET_PACKET_EVENT,
                        &req as *const AdapterEvent as *const c_void,
                        size_of::<AdapterEvent>() as u32,
                        null_mut(),
                        0,
                        &mut returned,
                        null_mut(),
                    );
                }
            }
            if !ev.is_null() {
                unsafe {
                    win32::CloseHandle(ev);
                }
            }
        }
        let mut guard = self.shared_handle.write().unwrap_or_else(|e| e.into_inner());
        let raw = *guard;
        *guard = 0;
        if raw != 0 && raw as isize != win32::INVALID_HANDLE_VALUE {
            unsafe {
                win32::CloseHandle(raw as *mut c_void);
            }
        }
        self.handle = null_mut();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ioctl_codes_match_winpkfilter_spec() {
        assert_eq!(IOCTL_NDISRD_GET_VERSION, 0x8300_20C0);
        assert_eq!(IOCTL_NDISRD_GET_TCPIP_INTERFACES, 0x8300_20C4);
        assert_eq!(IOCTL_NDISRD_SEND_PACKET_TO_ADAPTER, 0x8300_20C8);
        assert_eq!(IOCTL_NDISRD_SEND_PACKET_TO_MSTCP, 0x8300_20CC);
        assert_eq!(IOCTL_NDISRD_READ_PACKET, 0x8300_20D0);
        assert_eq!(IOCTL_NDISRD_SET_ADAPTER_MODE, 0x8300_20D4);
        assert_eq!(IOCTL_NDISRD_FLUSH_ADAPTER_PACKET_QUEUE, 0x8300_20D8);
        assert_eq!(IOCTL_NDISRD_SET_PACKET_EVENT, 0x8300_20DC);
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn test_intermediate_buffer_x64_layout() {
        assert_eq!(std::mem::size_of::<IntermediateBuffer>(), 0x61E);
        assert_eq!(std::mem::size_of::<AdapterMode>(), 12);
        assert_eq!(std::mem::size_of::<AdapterEvent>(), 16);
        assert_eq!(std::mem::size_of::<EthRequest>(), 16);
        assert_eq!(std::mem::size_of::<TcpAdapterList>(), 8836);
        assert_eq!(std::mem::size_of::<TcpAdapterListAligned>(), 8840);
        assert_eq!(std::mem::size_of::<AdapterModeAligned>(), 16);
    }
}

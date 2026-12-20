//! IOKitTransport: implementación real de SmcTransport vía AppleSMC (macOS).

use crate::smc::codec::SMC_STRUCT_SIZE;
use crate::smc::transport::SmcTransport;
use anyhow::{bail, Result};
use std::ffi::c_void;

type KernReturn = i32;
type MachPort = u32;

#[cfg_attr(target_os = "macos", link(name = "IOKit", kind = "framework"))]
unsafe extern "C" {
    fn mach_task_self() -> MachPort;
    fn IOServiceMatching(name: *const std::ffi::c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(main_port: MachPort, matching: *mut c_void) -> u32;
    fn IOServiceOpen(
        service: u32,
        owning_task: MachPort,
        kind: u32,
        connect: *mut u32,
    ) -> KernReturn;
    fn IOServiceClose(connect: u32) -> KernReturn;
    fn IOObjectRelease(object: u32) -> KernReturn;
    fn IOConnectCallStructMethod(
        connect: u32,
        selector: u32,
        input: *const c_void,
        input_size: usize,
        output: *mut c_void,
        output_size: *mut usize,
    ) -> KernReturn;
}

pub struct IOKitTransport {
    conn: u32,
}

impl IOKitTransport {
    pub fn open() -> Result<IOKitTransport> {
        // SAFETY: llamadas IOKit planas. `matching` lo consume GetMatchingService,
        // el service se libera antes de retornar, `conn` es out-pointer válido.
        unsafe {
            let matching = IOServiceMatching(c"AppleSMC".as_ptr());
            if matching.is_null() {
                bail!("IOServiceMatching(AppleSMC) falló");
            }
            let service = IOServiceGetMatchingService(0, matching); // 0 = kIOMainPortDefault
            if service == 0 {
                bail!("servicio AppleSMC no encontrado");
            }
            let mut conn = 0u32;
            let kr = IOServiceOpen(service, mach_task_self(), 0, &mut conn);
            IOObjectRelease(service);
            if kr != 0 {
                bail!("IOServiceOpen(AppleSMC) falló: {kr:#x}");
            }
            Ok(IOKitTransport { conn })
        }
    }
}

impl SmcTransport for IOKitTransport {
    fn call(&mut self, input: &[u8; SMC_STRUCT_SIZE]) -> anyhow::Result<[u8; SMC_STRUCT_SIZE]> {
        let mut output = [0u8; SMC_STRUCT_SIZE];
        let mut out_size: usize = SMC_STRUCT_SIZE;
        // SAFETY: input/output son buffers de exactamente SMC_STRUCT_SIZE bytes.
        let kr = unsafe {
            IOConnectCallStructMethod(
                self.conn,
                2, // SMC_SELECTOR
                input.as_ptr() as *const c_void,
                SMC_STRUCT_SIZE,
                output.as_mut_ptr() as *mut c_void,
                &mut out_size,
            )
        };
        if kr != 0 {
            if kr == 0xe00002c1u32 as i32 {
                // kIOReturnNotPrivileged
                anyhow::bail!("SMC: sin privilegios (ejecuta con sudo)");
            }
            anyhow::bail!("SMC call failed: {kr:#x}");
        }
        Ok(output)
    }
}

impl Drop for IOKitTransport {
    fn drop(&mut self) {
        // SAFETY: conn proviene de un IOServiceOpen exitoso y se cierra una vez.
        unsafe {
            IOServiceClose(self.conn);
        }
    }
}

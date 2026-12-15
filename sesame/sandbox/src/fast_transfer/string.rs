use crate::fast_transfer::vec::SandboxedVec;
use crate::FastTransfer;

#[cfg(not(target_arch = "wasm32"))]
use crate::SandboxInstance;

// Mimic memory layout of String so we can cast between and access ptr.
#[allow(dead_code)]
#[repr(transparent)]
pub struct SandboxedString {
    vec: SandboxedVec,
}

#[doc = "Library implementation of FastTransfer. Do not copy this docstring!"]
impl FastTransfer for String {
    #[cfg(not(target_arch = "wasm32"))]
    type TypeInSandbox = SandboxedString;

    #[cfg(not(target_arch = "wasm32"))]
    fn into_sandbox(outside: Self, sandbox: SandboxInstance) -> Self::TypeInSandbox {
        SandboxedString {
            vec: FastTransfer::into_sandbox(outside.into_bytes(), sandbox),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn out_of_sandbox(inside: &Self::TypeInSandbox, sandbox: SandboxInstance) -> Self {
        // The sandbox writes these bytes, so they may not be valid UTF-8.
        let bytes: Vec<u8> = FastTransfer::out_of_sandbox(&inside.vec, sandbox);
        String::from_utf8(bytes)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    }
}

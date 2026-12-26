//! Resolve exactly the extensions requested by the installed runtime. Keep SDK
//! search paths alive and independent of the process working directory.
// SPDX-License-Identifier: Apache-2.0
use super::api::*;
use ash::vk;
use std::{
    ffi::{c_char, CStr, CString},
    path::{Path, PathBuf},
    ptr,
};

fn wide(path: &Path) -> Box<[Wide]> {
    #[cfg(windows)]
    let units = {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide()
    };
    #[cfg(not(windows))]
    let text = path.to_string_lossy();
    #[cfg(not(windows))]
    let units = text.chars().map(u32::from);
    units.chain([0]).collect()
}

fn runtime_path() -> Option<PathBuf> {
    let platform = if cfg!(windows) {
        "Windows_x86_64"
    } else {
        "Linux_x86_64"
    };
    let explicit = std::env::var_os("DLSS_SDK")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .map(|root| root.join("lib").join(platform).join("rel"));
    let compiled = option_env!("NGX_LIBRARY_DIR").map(PathBuf::from);
    explicit
        .into_iter()
        .chain(compiled)
        .find(|path| path.is_absolute() && path.is_dir())
}

extern "C" fn log(message: *const c_char, _level: u32, component: u32) {
    if message.is_null() {
        return;
    }
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    use std::io::Write;
    let _ = writeln!(
        std::io::stderr().lock(),
        "NGX[{component}]: {}",
        text.trim_end()
    );
}

pub(crate) struct Environment {
    _runtime: Box<[Wide]>,
    _paths: Box<[*const Wide; 1]>,
    pub data: Box<[Wide]>,
    pub common: Box<Common>,
}
impl Environment {
    pub(crate) fn new(base: &Path, debug: bool) -> Self {
        // Zero search paths lets NGX use its normal discovery when the
        // development SDK has moved. An empty string could mean the CWD.
        let runtime = runtime_path().as_deref().map(wide).unwrap_or_default();
        let paths = Box::new([runtime.as_ptr()]);
        let data = wide(base);
        let common = Box::new(Common {
            directories: if runtime.is_empty() {
                ptr::null()
            } else {
                paths.as_ptr()
            },
            count: u32::from(!runtime.is_empty()),
            reserved: ptr::null_mut(),
            log: if debug { Some(log) } else { None },
            level: u32::from(debug),
            exclusive: false,
        });
        Self {
            _runtime: runtime,
            _paths: paths,
            data,
            common,
        }
    }
    fn request(&self, feature: u32) -> Discovery {
        Discovery {
            version: key::API_VERSION,
            feature,
            id_type: IDENTIFIER_PROJECT,
            project: PROJECT.as_ptr(),
            engine: CUSTOM,
            engine_version: ENGINE.as_ptr(),
            data: self.data.as_ptr(),
            common: &*self.common,
        }
    }
}

pub(crate) unsafe fn extensions(
    env: &Environment,
    features: &[u32],
    device: Option<(vk::Instance, vk::PhysicalDevice)>,
    available: &[vk::ExtensionProperties],
) -> Vec<CString> {
    let mut extra = Vec::<CString>::new();
    for &feature in features {
        let request = env.request(feature);
        let mut count = 0;
        let mut requirements = ptr::null_mut();
        let result = unsafe {
            match device {
                None => NVSDK_NGX_VULKAN_GetFeatureInstanceExtensionRequirements(
                    &request,
                    &mut count,
                    &mut requirements,
                ),
                Some((i, p)) => NVSDK_NGX_VULKAN_GetFeatureDeviceExtensionRequirements(
                    i,
                    p,
                    &request,
                    &mut count,
                    &mut requirements,
                ),
            }
        };
        if let Err(e) = check(result, "extension discovery") {
            eprintln!("DLSS feature {feature}: {e}");
            continue;
        }
        if count == 0 || count > 4096 || requirements.is_null() {
            continue;
        }
        for name in unsafe { std::slice::from_raw_parts(requirements, count as usize) } {
            let Ok(name) = name.extension_name_as_c_str() else {
                continue;
            };
            if !available
                .iter()
                .any(|p| p.extension_name_as_c_str() == Ok(name))
            {
                continue;
            }
            if !extra.iter().any(|item| item.as_c_str() == name) {
                extra.push(name.to_owned());
            }
        }
    }
    extra
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sdk_paths_use_native_wide_characters_with_a_terminator() {
        #[cfg(windows)]
        assert_eq!(*wide(Path::new("雪🐇")), [0x96ea, 0xd83d, 0xdc07, 0]);
        #[cfg(not(windows))]
        assert_eq!(*wide(Path::new("雪🐇")), [0x96ea, 0x1f407, 0]);
    }
}

use std::path::PathBuf;

/// Opens a native Windows "Open File" dialog (`comdlg32::GetOpenFileNameW`).
/// Returns `None` if cancelled or unsupported.
#[cfg(target_os = "windows")]
pub fn pick_open_file(title: &str, filter_label: &str, extension: &str) -> Option<PathBuf> {
    win32_file_dialog(false, title, "", filter_label, extension)
}

#[cfg(not(target_os = "windows"))]
pub fn pick_open_file(_title: &str, _filter_label: &str, _extension: &str) -> Option<PathBuf> {
    None
}

/// Opens a native Windows "Save File" dialog (`comdlg32::GetSaveFileNameW`).
/// Returns `None` if cancelled or unsupported.
#[cfg(target_os = "windows")]
pub fn pick_save_file(title: &str, default_name: &str, filter_label: &str, extension: &str) -> Option<PathBuf> {
    win32_file_dialog(true, title, default_name, filter_label, extension)
}

#[cfg(not(target_os = "windows"))]
pub fn pick_save_file(_title: &str, default_name: &str, _filter_label: &str, _extension: &str) -> Option<PathBuf> {
    Some(std::env::temp_dir().join(default_name))
}

#[cfg(target_os = "windows")]
fn win32_file_dialog(
    is_save: bool,
    title: &str,
    default_name: &str,
    filter_label: &str,
    extension: &str,
) -> Option<PathBuf> {
    use std::ffi::c_void;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: isize,
        h_instance: isize,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_custom_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *const c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
        fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    const OFN_OVERWRITEPROMPT: u32 = 0x0000_0002;
    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;

    let mut file_buf = vec![0u16; 1024];
    for (i, u) in default_name.encode_utf16().take(file_buf.len() - 1).enumerate() {
        file_buf[i] = u;
    }

    let ext_list = if extension.contains(';') {
        extension
            .split(';')
            .map(|s| format!("*.{}", s.trim().trim_start_matches("*.")))
            .collect::<Vec<_>>()
            .join(";")
    } else {
        format!("*.{}", extension.trim().trim_start_matches("*."))
    };
    let primary_ext = extension.split(';').next().unwrap_or(extension).trim().trim_start_matches("*.");

    let mut filter: Vec<u16> = Vec::new();
    filter.extend(format!("{filter_label} ({ext_list})").encode_utf16());
    filter.push(0);
    filter.extend(ext_list.encode_utf16());
    filter.push(0);
    filter.extend("All Files (*.*)".encode_utf16());
    filter.push(0);
    filter.extend("*.*".encode_utf16());
    filter.push(0);
    filter.push(0);

    let title_w: Vec<u16> = title.encode_utf16().chain([0]).collect();
    let ext_w: Vec<u16> = primary_ext.encode_utf16().chain([0]).collect();

    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: 0,
        h_instance: 0,
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_custom_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title_w.as_ptr(),
        flags: if is_save {
            OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
        } else {
            OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
        },
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: ext_w.as_ptr(),
        l_cust_data: 0,
        lpfn_hook: std::ptr::null(),
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };

    let ok = unsafe {
        if is_save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        }
    };
    if ok == 0 {
        return None;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    let path_str = String::from_utf16_lossy(&file_buf[..end]);
    if path_str.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}

use std::{io, ptr, slice};
use windows_sys::Win32::{
    Foundation::ERROR_NOT_FOUND,
    Security::Credentials::{
        CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW,
        CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW,
    },
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(crate) fn list(prefix: &str) -> io::Result<Vec<super::SavedViewer>> {
    use windows::core::PCWSTR;

    let filter = wide(&format!("{prefix}*"));
    let mut count = 0;
    let mut records = ptr::null_mut();
    if unsafe { CredEnumerateW(filter.as_ptr(), 0, &mut count, &mut records) } == 0 {
        let error = io::Error::last_os_error();
        return if error.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
            Ok(Vec::new())
        } else {
            Err(error)
        };
    }
    // Windows owns this array and its nul-terminated strings until CredFree.
    // Only the target and login are needed for the account chooser.
    let mut viewers = Vec::new();
    for entry in unsafe { slice::from_raw_parts(records, count as usize) } {
        let record = unsafe { &**entry };
        if record.Type != CRED_TYPE_GENERIC || record.UserName.is_null() {
            continue;
        }
        let target = unsafe { PCWSTR(record.TargetName).to_string() };
        let login = unsafe { PCWSTR(record.UserName).to_string() };
        if let (Ok(target), Ok(login)) = (target, login)
            && let Some(key) = target.strip_prefix(prefix)
            && let Some((id, _)) = url::form_urlencoded::parse(key.as_bytes()).next()
        {
            viewers.push(super::SavedViewer {
                id: id.into_owned(),
                login,
            });
        }
    }
    unsafe { CredFree(records.cast()) };
    viewers.sort_by(|a, b| a.login.cmp(&b.login).then_with(|| a.id.cmp(&b.id)));
    Ok(viewers)
}

pub(crate) fn read(target: &str) -> io::Result<Option<Vec<u8>>> {
    let target = wide(target);
    let mut credential = ptr::null_mut();
    // CredReadW initializes the output pointer and owns the entire returned
    // allocation, including the blob, until CredFree.
    if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) } == 0 {
        let error = io::Error::last_os_error();
        return if error.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
            Ok(None)
        } else {
            Err(error)
        };
    }
    let bytes = unsafe {
        let record = &*credential;
        let bytes = if record.CredentialBlobSize == 0 {
            Vec::new()
        } else {
            slice::from_raw_parts(record.CredentialBlob, record.CredentialBlobSize as usize)
                .to_vec()
        };
        CredFree(credential.cast());
        bytes
    };
    Ok(Some(bytes))
}

pub(crate) fn write(target: &str, login: &str, bytes: &mut [u8]) -> io::Result<()> {
    if bytes.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut target = wide(target);
    let mut login = wide(login);
    let record = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_mut_ptr(),
        UserName: login.as_mut_ptr(),
        CredentialBlobSize: bytes.len() as u32,
        CredentialBlob: bytes.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..CREDENTIALW::default()
    };
    // All borrowed buffers remain alive until this synchronous copy completes.
    if unsafe { CredWriteW(&record, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(crate) fn delete(target: &str) -> io::Result<()> {
    let target = wide(target);
    // CredDeleteW reads the nul-terminated name for the duration of the call.
    if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_NOT_FOUND as i32) {
            return Err(error);
        }
    }
    Ok(())
}

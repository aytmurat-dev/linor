//! Named pipes between the agent and its local processes (B.3, 1.5.3).

use crate::error::{Ctx, Result};
use crate::process::process_exe_path;
use crate::util::wide;
use linor_core::consts::PIPE_CLIENT_ACCESS;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use tokio::net::windows::named_pipe::{NamedPipeClient, NamedPipeServer, ServerOptions};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE, OPEN_EXISTING, SECURITY_IDENTIFICATION,
    SECURITY_SQOS_PRESENT,
};
use windows::Win32::System::Pipes::{
    GetNamedPipeClientProcessId, GetNamedPipeServerProcessId, GetNamedPipeServerSessionId,
};

/// Security descriptor built from SDDL text.
pub(crate) struct SecurityDescriptor(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is immutable heap memory owned by this value.
unsafe impl Send for SecurityDescriptor {}
// SAFETY: as above, it is only read.
unsafe impl Sync for SecurityDescriptor {}

impl SecurityDescriptor {
    pub(crate) fn from_sddl(sddl: &str) -> Result<Self> {
        let text = wide(sddl);
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `text` is zero-terminated; `sd` receives memory freed in `drop`.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(text.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
        }
        .ctx("ConvertStringSecurityDescriptorToSecurityDescriptorW")?;
        Ok(Self(sd))
    }

    /// Valid while `self` lives.
    pub(crate) fn raw(&self) -> PSECURITY_DESCRIPTOR {
        self.0
    }

    /// Valid while `self` lives.
    pub(crate) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: self.0 .0,
            bInheritHandle: false.into(),
        }
    }
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion call and freed once.
        unsafe {
            LocalFree(Some(HLOCAL(self.0 .0)));
        }
    }
}

/// Listening side. The name always has at least one free instance.
pub struct PipeServer {
    name: String,
    sd: SecurityDescriptor,
    next: NamedPipeServer,
}

fn instance(name: &str, sd: &SecurityDescriptor, first: bool) -> Result<NamedPipeServer> {
    let mut attributes = sd.attributes();
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first)
        .reject_remote_clients(true);
    // SAFETY: `attributes` points to a valid SECURITY_ATTRIBUTES for the whole call.
    let server =
        unsafe { options.create_with_security_attributes_raw(name, (&raw mut attributes).cast()) }?;
    Ok(server)
}

impl PipeServer {
    /// Fails when another process already uses the name.
    pub fn create(name: &str, sddl: &str) -> Result<Self> {
        let sd = SecurityDescriptor::from_sddl(sddl)?;
        let next = instance(name, &sd, true)?;
        Ok(Self {
            name: name.to_owned(),
            sd,
            next,
        })
    }

    /// Waits for a client. A new listening instance exists before this returns.
    pub async fn accept(&mut self) -> Result<NamedPipeServer> {
        let connected = self.next.connect().await;
        let fresh = instance(&self.name, &self.sd, false)?;
        let current = std::mem::replace(&mut self.next, fresh);
        connected?;
        Ok(current)
    }
}

fn handle_of(pipe: &impl AsRawHandle) -> HANDLE {
    HANDLE(pipe.as_raw_handle())
}

pub fn client_pid(pipe: &NamedPipeServer) -> Result<u32> {
    let mut pid = 0;
    // SAFETY: the pipe is open and `pid` receives the result.
    unsafe { GetNamedPipeClientProcessId(handle_of(pipe), &mut pid) }
        .ctx("GetNamedPipeClientProcessId")?;
    Ok(pid)
}

pub fn client_exe_path(pipe: &NamedPipeServer) -> Result<PathBuf> {
    process_exe_path(client_pid(pipe)?)
}

pub fn server_pid(pipe: &NamedPipeClient) -> Result<u32> {
    let mut pid = 0;
    // SAFETY: the pipe is open and `pid` receives the result.
    unsafe { GetNamedPipeServerProcessId(handle_of(pipe), &mut pid) }
        .ctx("GetNamedPipeServerProcessId")?;
    Ok(pid)
}

pub fn server_session_id(pipe: &NamedPipeClient) -> Result<u32> {
    let mut session = 0;
    // SAFETY: the pipe is open and `session` receives the result.
    unsafe { GetNamedPipeServerSessionId(handle_of(pipe), &mut session) }
        .ctx("GetNamedPipeServerSessionId")?;
    Ok(session)
}

pub struct PipeClient;

impl PipeClient {
    /// Opens the pipe with exactly the rights granted to interactive users. The server may
    /// identify this client but cannot act on its behalf.
    pub fn connect(name: &str) -> Result<NamedPipeClient> {
        let name = wide(name);
        // SAFETY: `name` is zero-terminated. The handle is overlapped, as tokio requires,
        // and its ownership moves to the tokio object.
        unsafe {
            let handle = CreateFileW(
                PCWSTR(name.as_ptr()),
                PIPE_CLIENT_ACCESS,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                None,
            )
            .ctx("CreateFileW")?;

            Ok(NamedPipeClient::from_raw_handle(handle.0)?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linor_core::consts::SDDL_UI;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn name(tag: &str) -> String {
        format!(r"\\.\pipe\linor-test-{tag}-{}", std::process::id())
    }

    /// The student's rights are enough to talk, but not to pose as the agent (B.3).
    #[tokio::test]
    async fn interactive_user_can_only_be_a_client() {
        let name = name("iu");
        let sd = SecurityDescriptor::from_sddl(SDDL_UI).unwrap();
        let mut server = instance(&name, &sd, true).unwrap();
        let mut client = PipeClient::connect(&name).unwrap();
        server.connect().await.unwrap();
        client.write_all(b"ping").await.unwrap();
        let mut buf = [0u8; 4];
        server.read_exact(&mut buf).await.unwrap();
        server.write_all(b"pong").await.unwrap();
        client.read_exact(&mut buf).await.unwrap();
        assert_eq!(&buf, b"pong");
        assert!(instance(&name, &sd, false).is_err());
    }

    #[tokio::test]
    async fn clients_are_accepted_one_after_another() {
        let name = name("rw");
        // The agent is SYSTEM; the account of the test needs its right to open instances.
        let sddl = format!("{SDDL_UI}(A;;GA;;;OW)");
        let mut server = PipeServer::create(&name, &sddl).unwrap();
        for _ in 0..2 {
            let mut client = PipeClient::connect(&name).unwrap();
            let mut conn = server.accept().await.unwrap();
            client.write_all(b"ping").await.unwrap();
            let mut buf = [0u8; 4];
            conn.read_exact(&mut buf).await.unwrap();
            conn.write_all(b"pong").await.unwrap();
            client.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"pong");
            assert_eq!(client_pid(&conn).unwrap(), std::process::id());
            assert_eq!(server_pid(&client).unwrap(), std::process::id());
            assert_eq!(
                client_exe_path(&conn).unwrap(),
                process_exe_path(std::process::id()).unwrap()
            );
        }
    }

    #[tokio::test]
    async fn taken_name_is_an_error() {
        let name = name("taken");
        let _first = PipeServer::create(&name, SDDL_UI).unwrap();
        assert!(PipeServer::create(&name, SDDL_UI).is_err());
        assert!(PipeClient::connect(r"\\.\pipe\linor-test-missing").is_err());
    }
}

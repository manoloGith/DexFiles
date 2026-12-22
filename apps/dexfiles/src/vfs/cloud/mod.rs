//! Google Drive and cloudbridge's encrypted vaults, through cloudbridge
//! (github.com/manoloGith/cloudbridge).
//!
//! A Drive is signed into once with Google in the system browser; its tokens are kept in the
//! app's private settings, like the passwords servers remember. A vault is a folder of a Drive
//! whose names and contents are encrypted on the device: its password never leaves it, and the
//! cloud only ever sees ciphertext (docs/nube.md).

mod http;

use std::collections::HashMap;
use std::future::poll_fn;
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use cloudbridge_core::{
    Backend, ByteRange, CloudPath, Error, Item, ItemKind, Subtree, WriteOpts, WriteSource,
};
use cloudbridge_gdrive::{GoogleDrive, SCOPE_DRIVE, SCOPE_DRIVE_FILE};
use cloudbridge_oauth::loopback::LoopbackReceiver;
use cloudbridge_oauth::{OAuthClient, RefreshingTokens, Tokens};
use cloudbridge_vault::Vault;

use super::servers::{Server, ServerId, ServerKind};
use super::{Fs, Kind, Progress, RawEntry};

/// The Google OAuth client DexFiles is built with (a «Desktop app» client: Google treats its
/// secret as public). Without one, each Drive needs the user's own client.
const BUILT_IN_CLIENT_ID: Option<&str> = option_env!("DEXFILES_GOOGLE_CLIENT_ID");
const BUILT_IN_CLIENT_SECRET: Option<&str> = option_env!("DEXFILES_GOOGLE_CLIENT_SECRET");

/// How long the browser has to come back from Google's sign-in page.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);

fn non_empty(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

/// Whether this build carries a Google client of its own.
pub fn has_built_in_client() -> bool {
    BUILT_IN_CLIENT_ID.and_then(non_empty).is_some()
}

/// The OAuth client of a Drive: the one typed in its settings, or the built-in one.
fn google_client(server: &Server) -> io::Result<OAuthClient> {
    let (id, secret) = match non_empty(&server.client_id) {
        Some(id) => (id, non_empty(&server.client_secret)),
        None => (
            BUILT_IN_CLIENT_ID
                .and_then(non_empty)
                .ok_or_else(|| super::other(crate::i18n::t("google_client_missing")))?,
            BUILT_IN_CLIENT_SECRET.and_then(non_empty),
        ),
    };
    let scope = if server.full_drive {
        SCOPE_DRIVE
    } else {
        SCOPE_DRIVE_FILE
    };
    Ok(OAuthClient::google(id, secret, &[scope]))
}

fn block_on<F: std::future::Future>(f: F) -> io::Result<F::Output> {
    Ok(super::net::runtime()?.block_on(f))
}

fn io_err(e: Error) -> io::Error {
    let kind = match &e {
        Error::NotFound(_) => io::ErrorKind::NotFound,
        Error::AlreadyExists(_) => io::ErrorKind::AlreadyExists,
        Error::NotAFolder(_) => io::ErrorKind::NotADirectory,
        Error::IsAFolder(_) => io::ErrorKind::IsADirectory,
        Error::QuotaExceeded => io::ErrorKind::StorageFull,
        Error::SessionExpired => io::ErrorKind::PermissionDenied,
        Error::Network(_) => io::ErrorKind::ConnectionAborted,
        _ => io::ErrorKind::Other,
    };
    io::Error::new(kind, e.to_string())
}

/// A Drive opened with a server's stored tokens.
fn open_drive(server: &Server) -> io::Result<GoogleDrive> {
    let tokens: Tokens = serde_json::from_str(&server.cloud_tokens)
        .map_err(|_| super::other(crate::i18n::t("google_sign_in_first")))?;
    let http: Arc<dyn cloudbridge_http::Http> = Arc::new(http::UreqHttp::new());
    let source = RefreshingTokens::new(google_client(server)?, http.clone(), tokens);
    Ok(GoogleDrive::new(http, Arc::new(source)))
}

/// Connect to a Google Drive or to a vault.
pub fn connect(server: &Server) -> io::Result<Arc<dyn Fs>> {
    match server.kind {
        ServerKind::GoogleDrive => {
            let drive = open_drive(server)?;
            // Fails now, not at the first listing, when the tokens were revoked.
            block_on(drive.user())?.map_err(io_err)?;
            Ok(Arc::new(CloudFs {
                backend: drive,
                trash: true,
            }))
        }
        ServerKind::Vault => {
            let base = server
                .base_server
                .and_then(super::servers::server)
                .filter(|s| s.kind == ServerKind::GoogleDrive)
                .ok_or_else(|| super::other(crate::i18n::t("vault_no_drive")))?;
            let drive: Arc<dyn Backend> = Arc::new(open_drive(&base)?);
            let folder = Subtree::new(drive, CloudPath::new(&server.share));
            let vault = block_on(Vault::open(folder, &server.password))?.map_err(io_err)?;
            Ok(Arc::new(CloudFs {
                backend: vault,
                trash: true,
            }))
        }
        _ => Err(super::other("not a cloud location")),
    }
}

/// A cloudbridge backend behind DexFiles' blocking [`Fs`].
struct CloudFs<B> {
    backend: B,
    /// Deleting sends to the provider's trash (Drive keeps it 30 days).
    trash: bool,
}

fn unix(t: Option<std::time::SystemTime>) -> Option<i64> {
    t.and_then(super::net::unix)
}

fn raw(item: &Item) -> RawEntry {
    RawEntry {
        name: item.name().to_owned(),
        kind: match item.kind {
            ItemKind::Folder => Kind::Dir,
            ItemKind::File => Kind::File,
        },
        size: item.size.unwrap_or(0),
        modified: unix(item.modified),
        created: None,
        symlink: false,
        readonly: false,
        hidden_attr: false,
    }
}

impl<B: Backend> Fs for CloudFs<B> {
    fn list(&self, path: &str) -> io::Result<Vec<RawEntry>> {
        let items = block_on(self.backend.list(&CloudPath::new(path)))?.map_err(io_err)?;
        Ok(items.iter().map(raw).collect())
    }

    fn stat(&self, path: &str) -> io::Result<RawEntry> {
        let path = CloudPath::new(path);
        match block_on(self.backend.stat(&path))?.map_err(io_err)? {
            Some(item) => Ok(raw(&item)),
            None => Err(io_err(Error::NotFound(path))),
        }
    }

    fn read_into(
        &self,
        path: &str,
        out: &mut dyn Write,
        progress: Progress<'_>,
    ) -> io::Result<u64> {
        block_on(async {
            let mut stream = self
                .backend
                .read(&CloudPath::new(path), ByteRange::FULL)
                .await
                .map_err(io_err)?;
            let mut total = 0u64;
            while let Some(chunk) = poll_fn(|cx| stream.as_mut().poll_next(cx)).await {
                let chunk = chunk.map_err(io_err)?;
                out.write_all(&chunk)?;
                total += chunk.len() as u64;
                if !progress(total) {
                    return Err(super::cancelled());
                }
            }
            out.flush()?;
            Ok(total)
        })?
    }

    fn read_head(&self, path: &str, limit: usize) -> io::Result<Vec<u8>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let range = ByteRange::new(0, limit as u64);
        let path = CloudPath::new(path);
        match block_on(cloudbridge_core::read_all(&self.backend, &path, range))? {
            Ok(bytes) => Ok(bytes.to_vec()),
            // Shorter than `limit` (or empty): the whole file.
            Err(Error::InvalidRange) => block_on(cloudbridge_core::read_all(
                &self.backend,
                &path,
                ByteRange::FULL,
            ))?
            .map(|b| b.to_vec())
            .map_err(io_err),
            Err(e) => Err(io_err(e)),
        }
    }

    fn write_from(
        &self,
        path: &str,
        input: &mut dyn Read,
        size: u64,
        progress: Progress<'_>,
    ) -> io::Result<u64> {
        // Drive and the vault both send a file in one go (the vault seals it whole), so it is
        // read here first; progress counts the reading.
        let mut data = Vec::with_capacity(usize::try_from(size).unwrap_or(0).min(64 << 20));
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = match input.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            data.extend_from_slice(&buf[..n]);
            if !progress(data.len() as u64) {
                return Err(super::cancelled());
            }
        }
        let n = data.len() as u64;
        let source = WriteSource::Bytes(bytes::Bytes::from(data));
        block_on(
            self.backend
                .write(&CloudPath::new(path), source, WriteOpts::default()),
        )?
        .map_err(io_err)?;
        Ok(n)
    }

    fn mkdir(&self, path: &str) -> io::Result<()> {
        block_on(self.backend.mkdir(&CloudPath::new(path)))?
            .map_err(io_err)
            .map(|_| ())
    }

    fn remove_file(&self, path: &str) -> io::Result<()> {
        block_on(self.backend.delete(&CloudPath::new(path), self.trash))?.map_err(io_err)
    }

    fn remove_dir(&self, path: &str) -> io::Result<()> {
        let path = CloudPath::new(path);
        // Only empty folders, as the interface expects (a backend deletes folders whole).
        if !block_on(self.backend.list(&path))?
            .map_err(io_err)?
            .is_empty()
        {
            return Err(io::Error::new(
                io::ErrorKind::DirectoryNotEmpty,
                "folder not empty",
            ));
        }
        block_on(self.backend.delete(&path, self.trash))?.map_err(io_err)
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        block_on(
            self.backend
                .rename(&CloudPath::new(from), &CloudPath::new(to)),
        )?
        .map_err(io_err)
        .map(|_| ())
    }

    fn space(&self, _path: &str) -> Option<(u64, u64)> {
        let quota = block_on(self.backend.quota()).ok()?.ok()?;
        Some((quota.free(), quota.total))
    }
}

/// What a Google sign-in brought: the tokens (as stored) and the account's address.
#[derive(Clone, Debug)]
pub struct SignedIn {
    pub tokens: String,
    pub email: String,
}

type SignIns = HashMap<ServerId, Option<Result<SignedIn, String>>>;

/// Sign-ins in progress (`None`) or finished, by server.
static SIGN_INS: Mutex<Option<SignIns>> = Mutex::new(None);

fn sign_ins<T>(f: impl FnOnce(&mut SignIns) -> T) -> T {
    f(SIGN_INS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new))
}

/// Start signing `server` into Google: the browser opens Google's page and comes back to a
/// one-shot listener on 127.0.0.1. [`sign_in_result`] tells when it is over.
pub fn start_sign_in(server: &Server) {
    let server = server.clone();
    sign_ins(|m| m.insert(server.id, None));
    std::thread::spawn(move || {
        let result = sign_in(&server).map_err(|e| e.to_string());
        if let Err(e) = &result {
            log::warn!("dexfiles: Google sign-in failed: {e}");
        }
        sign_ins(|m| m.insert(server.id, Some(result)));
    });
}

/// Whether a sign-in is waiting for the browser.
pub fn signing_in(id: ServerId) -> bool {
    sign_ins(|m| matches!(m.get(&id), Some(None)))
}

/// The outcome of a finished sign-in (once).
pub fn sign_in_result(id: ServerId) -> Option<Result<SignedIn, String>> {
    sign_ins(|m| match m.get(&id) {
        Some(Some(_)) => m.remove(&id).flatten(),
        _ => None,
    })
}

fn sign_in(server: &Server) -> io::Result<SignedIn> {
    let client = google_client(server)?;
    let receiver = LoopbackReceiver::bind().map_err(super::other)?;
    let redirect = receiver.redirect_uri().map_err(super::other)?;
    let request = client
        .authorization_request(&redirect)
        .map_err(super::other)?;
    crate::platform::open_url(&request.url).map_err(super::other)?;
    let code = receiver
        .wait(&request.state, SIGN_IN_TIMEOUT)
        .map_err(super::other)?;
    let http = http::UreqHttp::new();
    let tokens = block_on(client.exchange_code(&http, &request, &code))?.map_err(super::other)?;
    if tokens.refresh_token.is_none() {
        return Err(super::other(crate::i18n::t("google_no_refresh")));
    }
    let drive = GoogleDrive::new(
        Arc::new(http::UreqHttp::new()),
        Arc::new(cloudbridge_oauth::StaticToken(tokens.access_token.clone())),
    );
    let user = block_on(drive.user())?.map_err(io_err)?;
    Ok(SignedIn {
        tokens: serde_json::to_string(&tokens).map_err(super::other)?,
        email: user.email.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use cloudbridge_local::LocalFolder;
    use cloudbridge_vault::KdfParams;

    fn put(fs: &dyn Fs, path: &str, data: &[u8]) {
        let mut input = data;
        assert_eq!(
            fs.write_from(path, &mut input, data.len() as u64, &mut |_| true)
                .unwrap(),
            data.len() as u64
        );
    }

    fn get(fs: &dyn Fs, path: &str) -> Vec<u8> {
        let mut out = Vec::new();
        fs.read_into(path, &mut out, &mut |_| true).unwrap();
        out
    }

    fn exercise(fs: &dyn Fs) {
        fs.mkdir("/Docs").unwrap();
        put(fs, "/Docs/nota.txt", b"hola nube");
        assert_eq!(get(fs, "/Docs/nota.txt"), b"hola nube");
        assert_eq!(fs.read_head("/Docs/nota.txt", 4).unwrap(), b"hola");
        assert_eq!(fs.read_head("/Docs/nota.txt", 1000).unwrap(), b"hola nube");
        let st = fs.stat("/Docs/nota.txt").unwrap();
        assert_eq!((st.kind, st.size), (Kind::File, 9));
        assert_eq!(fs.stat("/Docs").unwrap().kind, Kind::Dir);
        assert_eq!(
            fs.stat("/nada").unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        fs.rename("/Docs/nota.txt", "/Docs/otra.txt").unwrap();
        let names: Vec<_> = fs
            .list("/Docs")
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, vec!["otra.txt".to_owned()]);
        assert!(fs.remove_dir("/Docs").is_err(), "only empty folders");
        fs.remove_file("/Docs/otra.txt").unwrap();
        fs.remove_dir("/Docs").unwrap();
        assert!(fs.list("/").unwrap().is_empty());
    }

    #[test]
    fn plain_folders_work_through_the_adapter() {
        let dir = tempfile::tempdir().unwrap();
        let fs = CloudFs {
            backend: LocalFolder::new(dir.path()).unwrap(),
            trash: false,
        };
        exercise(&fs);
    }

    #[test]
    fn vaults_work_through_the_adapter_and_hide_everything() {
        let dir = tempfile::tempdir().unwrap();
        let local = LocalFolder::new(dir.path()).unwrap();
        let (vault, _recovery) = block_on(Vault::create(
            local,
            "contraseña larga",
            KdfParams::insecure_for_tests(),
        ))
        .unwrap()
        .unwrap();
        let fs = CloudFs {
            backend: vault,
            trash: false,
        };
        fs.mkdir("/Secreto").unwrap();
        put(&fs, "/Secreto/clave.txt", b"nadie lo lee");
        assert_eq!(get(&fs, "/Secreto/clave.txt"), b"nadie lo lee");
        // On disk: neither the names nor the content.
        for entry in walk(dir.path()) {
            let name = entry.to_string_lossy().into_owned();
            assert!(
                !name.contains("Secreto") && !name.contains("clave"),
                "{name}"
            );
            if entry.is_file() {
                let bytes = std::fs::read(&entry).unwrap();
                assert!(!bytes.windows(12).any(|w| w == b"nadie lo lee"));
            }
        }
        fs.remove_file("/Secreto/clave.txt").unwrap();
        fs.remove_dir("/Secreto").unwrap();
        exercise(&fs);
        // The wrong password does not open it.
        let local = LocalFolder::new(dir.path()).unwrap();
        assert!(block_on(Vault::open(local, "otra")).unwrap().is_err());
    }

    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.extend(walk(&path));
            }
            out.push(path);
        }
        out
    }

    #[test]
    fn errors_keep_their_kind() {
        assert_eq!(
            io_err(Error::NotFound(CloudPath::new("/a"))).kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            io_err(Error::AlreadyExists(CloudPath::new("/a"))).kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            io_err(Error::Other("x".into())).kind(),
            io::ErrorKind::Other
        );
    }

    #[test]
    fn a_drive_needs_a_client_and_tokens() {
        let mut s = Server::new(ServerId(1), ServerKind::GoogleDrive);
        s.client_id = "id.apps.googleusercontent.com".into();
        s.client_secret = " secret ".into();
        let client = google_client(&s).unwrap();
        assert_eq!(client.client_secret.as_deref(), Some("secret"));
        assert_eq!(client.scopes, vec![SCOPE_DRIVE.to_owned()]);
        s.full_drive = false;
        assert_eq!(
            google_client(&s).unwrap().scopes,
            vec![SCOPE_DRIVE_FILE.to_owned()]
        );
        // Without stored tokens there is nothing to connect with.
        assert!(open_drive(&s).is_err());
    }
}

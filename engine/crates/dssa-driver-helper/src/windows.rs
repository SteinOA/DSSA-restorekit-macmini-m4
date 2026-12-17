//! The real [`System`]: Windows' own tools, started by absolute path. Nothing
//! here takes a path or a value from the caller. Certificate and catalog work
//! goes through PowerShell because Windows has no separate tool for it, the same
//! way the package of 24 October 2026 was made.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::journal::{self, Entry};
use crate::lifecycle::{CertEntry, Res, Store, System};

const INF_NAME: &str = "macmini_restore_1905.inf";
const CAT_NAME: &str = "macmini_restore_1905.cat";
pub const INF: &[u8] = include_bytes!("../package/macmini_restore_1905.inf");
/// Nobody else's certificate has this subject, and cleanup goes by it.
const SUBJECT: &str = "CN=DSSA Mac mini M4 Restore Driver";
/// Held by `restorekit dssa restore` until it exits.
const RESTORE_MUTEX: &str = "Global\\DSSA-Mac-mini-M4-Restore-Running";

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const SYNCHRONIZE: u32 = 0x0010_0000;
const REBOOT_REQUIRED: i32 = 3010;

extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    fn OpenMutexW(access: u32, inherit: i32, name: *const u16) -> *mut std::ffi::c_void;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

const MAKE_CATALOG: &str = r#"
$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue'
$dir=$env:DSSA_WORK
$cat=Join-Path $dir '@CAT@'
$cert=New-SelfSignedCertificate -Type CodeSigningCert -Subject '@SUBJECT@' -CertStoreLocation Cert:\LocalMachine\My -KeyUsage DigitalSignature -NotAfter (Get-Date).AddDays(7) -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3')
New-FileCatalog -Path $dir -CatalogFilePath $cat -CatalogVersion 2 | Out-Null
$signed=Set-AuthenticodeSignature -FilePath $cat -Certificate $cert
if($signed.SignerCertificate.Thumbprint -ne $cert.Thumbprint){throw 'Katalogfilen ble ikke signert.'}
$thumb=$cert.Thumbprint
Remove-Item -LiteralPath ('Cert:\LocalMachine\My\'+$thumb) -DeleteKey -Confirm:$false
"THUMB $thumb"
"#;

const ADD_TRUST: &str = r#"
$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue'
$dir=$env:DSSA_WORK
$cat=Join-Path $dir '@CAT@'
$cert=(Get-AuthenticodeSignature -LiteralPath $cat).SignerCertificate
if($cert.Subject -cne '@SUBJECT@' -or $cert.HasPrivateKey){throw 'Katalogfilen har feil sertifikat.'}
foreach($name in 'Root','TrustedPublisher'){
 $store=[Security.Cryptography.X509Certificates.X509Store]::new($name,[Security.Cryptography.X509Certificates.StoreLocation]::LocalMachine)
 try{$store.Open([Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite);$store.Add($cert)}finally{$store.Close()}
}
if((Get-AuthenticodeSignature -LiteralPath $cat).Status -ne 'Valid'){throw 'Signaturen er ikke gyldig etter at tillit er lagt til.'}
if((Test-FileCatalog -Path $dir -CatalogFilePath $cat) -ne 'Valid'){throw 'Katalogfilen stemmer ikke med INF-filen.'}
"#;

const LIST_CERTS: &str = r#"
$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue'
foreach($s in 'Root','TrustedPublisher','My'){
 foreach($c in @(Get-ChildItem ('Cert:\LocalMachine\'+$s) | Where-Object {$_.Subject -ceq '@SUBJECT@'})){
  "CERT $s $($c.Thumbprint) $($c.HasPrivateKey)"
 }
}
"#;

const REMOVE_CERTS: &str = r#"
$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue'
foreach($s in 'Root','TrustedPublisher','My'){
 foreach($c in @(Get-ChildItem ('Cert:\LocalMachine\'+$s) | Where-Object {$_.Subject -ceq '@SUBJECT@'})){
  if($c.HasPrivateKey){Remove-Item -LiteralPath $c.PSPath -DeleteKey -Confirm:$false}else{Remove-Item -LiteralPath $c.PSPath -Confirm:$false}
 }
}
"#;

/// Every PID 1905 entry that uses this package, present or not. Prints no
/// instance ID, because that holds the Mac's ECID.
const NODES: &str = r#"
$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue'
function Get-OurNodes {
 foreach($d in @(Get-PnpDevice | Where-Object {$_.InstanceId -like 'USB\VID_05AC&PID_1905\*'})){
  $inf=(Get-PnpDeviceProperty -InstanceId $d.InstanceId -KeyName DEVPKEY_Device_DriverInfPath).Data
  if([string]$inf -ine $env:DSSA_PUBLISHED){continue}
  if('USB\VID_05AC&PID_1905' -notin @((Get-PnpDeviceProperty -InstanceId $d.InstanceId -KeyName DEVPKEY_Device_HardwareIds).Data)){continue}
  [pscustomobject]@{Id=$d.InstanceId;Present=[bool](Get-PnpDeviceProperty -InstanceId $d.InstanceId -KeyName DEVPKEY_Device_IsPresent).Data}
 }
}
"#;

const DEVICE_PRESENT: &str = "\nif(@(Get-OurNodes | Where-Object Present).Count){'PRESENT'}\n";

const REMOVE_ABSENT_NODES: &str = r#"
foreach($n in @(Get-OurNodes | Where-Object {-not $_.Present})){
 & $env:DSSA_PNPUTIL /remove-device $n.Id | Out-Null
 if($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 3010){throw 'Windows fjernet ikke den frakoblede enhetsoppføringen.'}
}
"#;

fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text).encode_wide().chain(std::iter::once(0)).collect()
}

fn system_dir() -> Res<PathBuf> {
    let mut buffer = [0u16; 512];
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err("Fant ikke Windows-mappen.".into());
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..length])))
}

/// `-EncodedCommand` wants base64 of UTF-16LE.
fn encoded_command(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for chunk in bytes.chunks(3) {
        let group = u32::from(chunk[0]) << 16
            | u32::from(*chunk.get(1).unwrap_or(&0)) << 8
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(TABLE[(group >> (18 - 6 * index) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn fill(script: &str) -> String {
    script.replace("@SUBJECT@", SUBJECT).replace("@CAT@", CAT_NAME)
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn is_reparse_point(path: &Path) -> Res<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err("Fikk ikke lest programmets mappe.".into()),
    }
}

fn parse_cert_line(line: &str) -> Option<CertEntry> {
    let mut parts = line.split(' ');
    if parts.next()? != "CERT" {
        return None;
    }
    let store = match parts.next()? {
        "Root" => Store::Root,
        "TrustedPublisher" => Store::TrustedPublisher,
        "My" => Store::My,
        _ => return None,
    };
    let thumbprint = parts.next().filter(|text| journal::is_thumbprint(text))?.to_owned();
    let has_key = parts.next()? == "True";
    Some(CertEntry { store, thumbprint, has_key })
}

pub struct Windows {
    root: PathBuf,
    system: PathBuf,
    our_hash: String,
    #[cfg(feature = "crash-test")]
    notes: u32,
}

impl Windows {
    pub fn new() -> Res<Self> {
        let data = std::env::var_os("ProgramData").ok_or("Fant ikke ProgramData-mappen.")?;
        Ok(Windows {
            root: PathBuf::from(data).join("DSSA"),
            system: system_dir()?,
            our_hash: sha256(INF),
            #[cfg(feature = "crash-test")]
            notes: 0,
        })
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn journal(&self) -> PathBuf {
        self.root.join("journal.txt")
    }

    fn inf_dir(&self) -> Res<PathBuf> {
        self.system.parent().map(|windows| windows.join("INF")).ok_or_else(|| "Fant ikke INF-mappen.".to_owned())
    }

    fn tool(&self, name: &str) -> PathBuf {
        self.system.join(name)
    }

    fn powershell(&self, script: &str, published: Option<&str>) -> Res<String> {
        let mut command = Command::new(self.tool("WindowsPowerShell\\v1.0\\powershell.exe"));
        command
            .args(["-NoProfile", "-NonInteractive", "-OutputFormat", "Text", "-ExecutionPolicy", "Bypass", "-EncodedCommand"])
            .arg(encoded_command(&fill(script)))
            .env("DSSA_WORK", self.work())
            .env("DSSA_PNPUTIL", self.tool("pnputil.exe"));
        if let Some(published) = published {
            command.env("DSSA_PUBLISHED", published);
        }
        let output = command.output().map_err(|_| "Fikk ikke startet PowerShell.".to_owned())?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            let detail = String::from_utf8_lossy(&output.stderr);
            Err(format!("Windows meldte feil: {}", detail.chars().take(400).collect::<String>().trim()))
        }
    }

    fn pnputil(&self, args: &[&str], failure: &str) -> Res<()> {
        let status = Command::new(self.tool("pnputil.exe"))
            .args(args)
            .stdout(std::process::Stdio::null())
            .status()
            .map_err(|_| "Fikk ikke startet pnputil.".to_owned())?;
        match status.code() {
            Some(0 | REBOOT_REQUIRED) => Ok(()),
            code => Err(format!("{failure} (kode {code:?}).")),
        }
    }

    fn icacls(&self, args: &[&str]) -> Res<()> {
        let status = Command::new(self.tool("icacls.exe"))
            .arg(&self.root)
            .args(args)
            .stdout(std::process::Stdio::null())
            .status()
            .map_err(|_| "Fikk ikke startet icacls.".to_owned())?;
        if status.success() {
            Ok(())
        } else {
            Err("Fikk ikke låst programmets mappe.".into())
        }
    }
}

impl System for Windows {
    fn root_exists(&self) -> Res<bool> {
        Ok(fs::symlink_metadata(&self.root).is_ok())
    }

    /// Anyone may create a folder in ProgramData, so this one may be planted.
    /// It must not be a link, and SIDs are used because group names follow the
    /// language of Windows.
    fn prepare_root(&mut self) -> Res<()> {
        if is_reparse_point(&self.root)? {
            return Err("Programmets mappe er en lenke. Ingenting er endret.".into());
        }
        fs::create_dir_all(&self.root).map_err(|_| "Fikk ikke laget programmets mappe.".to_owned())?;
        self.icacls(&["/setowner", "*S-1-5-32-544"])?;
        self.icacls(&[
            "/inheritance:r",
            "/grant:r",
            "*S-1-5-18:(OI)(CI)F",
            "*S-1-5-32-544:(OI)(CI)F",
            "*S-1-5-32-545:(OI)(CI)RX",
        ])?;
        if is_reparse_point(&self.root)? || is_reparse_point(&self.journal())? || is_reparse_point(&self.work())? {
            return Err("Programmets mappe inneholder en lenke. Ingenting er endret.".into());
        }
        Ok(())
    }

    fn prepare_work(&mut self) -> Res<()> {
        let work = self.work();
        if work.exists() {
            fs::remove_dir_all(&work).map_err(|_| "Fikk ikke tømt arbeidsmappen.".to_owned())?;
        }
        fs::create_dir(&work).map_err(|_| "Fikk ikke laget arbeidsmappen.".to_owned())?;
        fs::write(work.join(INF_NAME), INF).map_err(|_| "Fikk ikke skrevet INF-filen.".to_owned())
    }

    fn make_signed_catalog(&mut self) -> Res<String> {
        let output = self.powershell(MAKE_CATALOG, None)?;
        output
            .lines()
            .find_map(|line| line.strip_prefix("THUMB "))
            .map(str::trim)
            .filter(|text| journal::is_thumbprint(text))
            .map(str::to_owned)
            .ok_or_else(|| "Fikk ikke lest sertifikatets avtrykk.".to_owned())
    }

    fn add_trust(&mut self) -> Res<()> {
        self.powershell(ADD_TRUST, None).map(drop)
    }

    /// Stages the package only, without `/install`, as on 24 October.
    fn add_package(&mut self) -> Res<()> {
        let inf = self.work().join(INF_NAME);
        let inf = inf.to_str().ok_or("Mappenavnet kan ikke brukes.")?.to_owned();
        self.pnputil(&["/add-driver", &inf], "Windows la ikke til driverpakken")
    }

    fn remove_work(&mut self) -> Res<()> {
        let work = self.work();
        if work.exists() {
            fs::remove_dir_all(&work).map_err(|_| "Fikk ikke fjernet arbeidsmappen.".to_owned())?;
        }
        Ok(())
    }

    fn remove_root(&mut self) -> Res<()> {
        if self.root_exists()? {
            fs::remove_dir_all(&self.root).map_err(|_| "Fikk ikke fjernet programmets mappe.".to_owned())?;
        }
        Ok(())
    }

    fn note(&mut self, entry: Entry) -> Res<()> {
        let failed = |_| "Fikk ikke skrevet til oppryddingsregisteret. Ingenting mer er endret.".to_owned();
        let path = self.journal();
        let is_new = !path.exists();
        let mut file = fs::OpenOptions::new().create(true).append(true).open(&path).map_err(failed)?;
        if is_new {
            writeln!(file, "{}", journal::HEADER).map_err(failed)?;
        }
        writeln!(file, "{entry}").map_err(failed)?;
        file.sync_all().map_err(failed)?;
        #[cfg(feature = "crash-test")]
        {
            self.notes += 1;
            if std::env::var("DSSA_CRASH_AT").ok().as_deref() == Some(self.notes.to_string().as_str()) {
                std::process::exit(99);
            }
        }
        Ok(())
    }

    fn entries(&self) -> Res<Option<Vec<Entry>>> {
        match fs::read_to_string(self.journal()) {
            Ok(text) => Ok(journal::parse(&text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err("Fikk ikke lest oppryddingsregisteret.".into()),
        }
    }

    fn inf_snapshot(&self) -> Res<BTreeMap<String, String>> {
        let failed = |_| "Fikk ikke lest Windows sine driverpakker.".to_owned();
        let mut snapshot = BTreeMap::new();
        for item in fs::read_dir(self.inf_dir()?).map_err(failed)? {
            let item = item.map_err(failed)?;
            let name = item.file_name().to_string_lossy().into_owned();
            if journal::is_published_name(&name) {
                snapshot.insert(name, sha256(&fs::read(item.path()).map_err(failed)?));
            }
        }
        Ok(snapshot)
    }

    fn ours(&self, snapshot: &BTreeMap<String, String>) -> Vec<String> {
        snapshot
            .iter()
            .filter(|(_, hash)| **hash == self.our_hash)
            .map(|(name, _)| name.clone())
            .collect()
    }

    fn certs(&self) -> Res<Vec<CertEntry>> {
        let output = self.powershell(LIST_CERTS, None)?;
        output
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| parse_cert_line(line.trim()).ok_or_else(|| "Fikk ikke lest sertifikatene.".to_owned()))
            .collect()
    }

    fn device_present_on(&self, published: &str) -> Res<bool> {
        let output = self.powershell(&format!("{NODES}{DEVICE_PRESENT}"), Some(published))?;
        Ok(output.contains("PRESENT"))
    }

    fn remove_absent_nodes(&mut self, published: &str) -> Res<()> {
        self.powershell(&format!("{NODES}{REMOVE_ABSENT_NODES}"), Some(published)).map(drop)
    }

    /// Never `/force` and never `/uninstall`.
    fn remove_package(&mut self, published: &str) -> Res<()> {
        if !journal::is_published_name(published) {
            return Err("Uventet navn på driverpakken.".into());
        }
        self.pnputil(&["/delete-driver", published], "Windows fjernet ikke driverpakken")
    }

    fn remove_certs(&mut self) -> Res<()> {
        self.powershell(REMOVE_CERTS, None).map(drop)
    }

    fn restore_running(&self) -> Res<bool> {
        let name = wide(RESTORE_MUTEX);
        unsafe {
            let handle = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
            if handle.is_null() {
                return Ok(false);
            }
            CloseHandle(handle);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inf_is_the_one_that_worked_on_24_october() {
        assert_eq!(sha256(INF), "96900a82e846bde1999787c566d8b22dc52d108545b9e76fcaa4da2f79334e02");
    }

    #[test]
    fn the_inf_only_names_pid_1905() {
        let text = std::str::from_utf8(INF).unwrap();
        assert_eq!(text.matches("USB\\VID_").count(), 1);
        assert!(text.contains("USB\\VID_05AC&PID_1905"));
        for forbidden in ["AddService", "CopyFiles", "UpperFilters", "LowerFilters"] {
            assert!(!text.contains(forbidden), "{forbidden}");
        }
    }

    #[test]
    fn encoded_command_is_base64_of_utf16le() {
        assert_eq!(encoded_command("a"), "YQA=");
        assert_eq!(encoded_command("ab"), "YQBiAA==");
        assert_eq!(encoded_command("abc"), "YQBiAGMA");
    }

    #[test]
    fn cert_lines_are_read_strictly() {
        let thumb = "A".repeat(40);
        assert_eq!(
            parse_cert_line(&format!("CERT My {thumb} True")),
            Some(CertEntry { store: Store::My, thumbprint: thumb.clone(), has_key: true })
        );
        assert_eq!(parse_cert_line(&format!("CERT Disallowed {thumb} True")), None);
        assert_eq!(parse_cert_line("CERT My short False"), None);
    }

    #[test]
    fn the_scripts_never_force_and_never_print_an_instance_id() {
        for script in [NODES, REMOVE_ABSENT_NODES, REMOVE_CERTS, DEVICE_PRESENT] {
            assert!(!script.contains("/force"));
            assert!(!script.contains("/uninstall"));
            assert!(!script.contains("/subtree"));
        }
        assert!(!DEVICE_PRESENT.contains("Id"));
    }
}

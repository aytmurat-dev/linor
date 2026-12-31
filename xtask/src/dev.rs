//! `cargo xtask dev`: development-only commands that act as an organization and a teacher.

use anyhow::{bail, ensure, Context, Result};
use clap::{Subcommand, ValueEnum};
use linor_core::applocker::build_xml;
use linor_core::consts::{ALPN_ADMIN, ALPN_SESSION};
use linor_core::crypto::{sha256_hex, KeyPair, Pk};
use linor_core::doc::{
    sign_doc, DocKind, MembershipDoc, PermitDoc, RevocationsDoc, Role, RoomDoc, SignedDoc,
};
use linor_core::lists::CategoryList;
use linor_core::policy::base::{needed_format, ApplockerMode, PolicySettings};
use linor_core::policy::BasePolicy;
use linor_core::proto::{
    valid_pc_name, HelloArgs, HelloData, ListPutArgs, SoftJobInfo, SoftJobsData, SoftPutArgs,
};
use linor_core::soft::{detect, quiet_install, InstallerExt, InstallerKind, SoftJob, Step};
use linor_core::time::now_ms;
use linor_core::wallpaper::{Wallpaper, WallpaperStyle};
use linor_net::endpoint::{build_lan_endpoint, build_net_endpoint, lan_addr, net_addr};
use linor_net::rpc::{RpcClient, RpcError};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;

const ORG_KEY: &str = "org.key";
const TEACHER_KEY: &str = "teacher.key";
const RECOVERY_KEY: &str = "recovery.key";
const PERMIT: &str = "permit.json";
const ROOM: &str = "room.lnrroom";

#[derive(Subcommand)]
pub enum DevCmd {
    /// Create an organization key, a teacher key, a permit and a room document.
    OrgNew {
        #[arg(long)]
        out: PathBuf,
    },
    /// Print a membership document for an agent.
    Membership {
        #[arg(long)]
        org: PathBuf,
        #[arg(long)]
        agent: String,
        #[arg(long)]
        name: String,
    },
    /// Print a signed base policy; the file holds the policy without serial, room and time.
    Policy {
        #[arg(long)]
        org: PathBuf,
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        room: Uuid,
        #[arg(long)]
        serial: u64,
    },
    /// Print a signed list of revoked permits.
    Revocations {
        #[arg(long)]
        org: PathBuf,
        #[arg(long)]
        serial: u64,
        #[arg(long, num_args = 1..)]
        revoke: Vec<Uuid>,
    },
    /// Send `hello` and one command to an agent.
    Call {
        #[arg(long)]
        org: PathBuf,
        /// Address on the local network.
        #[arg(long, required_unless_present = "net")]
        addr: Option<SocketAddr>,
        /// Relay address: connect over the internet instead (Phase 6).
        #[arg(long, conflicts_with = "addr")]
        net: Option<String>,
        #[arg(long)]
        agent: String,
        #[arg(long, value_enum, default_value = "session")]
        alpn: Alpn,
        #[arg(long)]
        op: String,
        /// JSON text, or `@file` to read it from a file.
        #[arg(long, default_value = "{}")]
        args: String,
    },
    /// Send a list file to an agent (Phase 5).
    PutList {
        #[arg(long)]
        org: PathBuf,
        #[arg(long)]
        addr: SocketAddr,
        #[arg(long)]
        agent: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        file: PathBuf,
    },
    /// Install an `.msi` or remove a program, and wait for the end (Phase 10).
    Soft {
        #[arg(long)]
        org: PathBuf,
        #[arg(long)]
        addr: SocketAddr,
        #[arg(long)]
        agent: String,
        #[arg(long)]
        name: String,
        #[arg(long, required_unless_present = "remove")]
        file: Option<PathBuf>,
        /// Key of the program in the list of the agent.
        #[arg(long, conflicts_with = "file")]
        remove: Option<String>,
    },
    /// Send the picture of the room; the lesson has to be taken before.
    Wallpaper {
        #[arg(long)]
        org: PathBuf,
        #[arg(long)]
        addr: SocketAddr,
        #[arg(long)]
        agent: String,
        #[arg(long)]
        file: PathBuf,
    },
    /// Print the AppLocker policy.
    Applocker {
        #[arg(long)]
        mode: String,
        #[arg(long)]
        dev_mode: bool,
        /// Give it to this computer, like the agent does; only on a disposable one.
        #[arg(long)]
        set: bool,
    },
    /// Take the lesson, get pictures of the screen and show a demonstration (Phase 4).
    Screen {
        #[arg(long)]
        org: PathBuf,
        #[arg(long)]
        addr: SocketAddr,
        #[arg(long)]
        agent: String,
        /// Directory for `thumb.jpg`.
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 5)]
        demo_s: u64,
    },
    /// Print the public key of an identity file.
    PublicKey {
        #[arg(long)]
        seed_file: PathBuf,
    },
    /// Find two seeds whose computers show the same short code.
    CodeTwins,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Alpn {
    Session,
    Admin,
}

pub fn run(cmd: DevCmd) -> Result<()> {
    match cmd {
        DevCmd::OrgNew { out } => org_new(&out),
        DevCmd::Membership { org, agent, name } => membership(&org, &agent, &name),
        DevCmd::Policy {
            org,
            file,
            room,
            serial,
        } => policy(&org, &file, room, serial),
        DevCmd::Revocations {
            org,
            serial,
            revoke,
        } => {
            let list = RevocationsDoc {
                serial,
                issued_ms: now_ms(),
                revoked: revoke,
            };
            print_signed(&org, DocKind::Revocations, &list)
        }
        DevCmd::Call {
            org,
            addr,
            net,
            agent,
            alpn,
            op,
            args,
        } => {
            let target = match (net, addr) {
                (Some(relay), _) => Target::Net(relay),
                (None, Some(addr)) => Target::Lan(addr),
                (None, None) => bail!("--addr or --net is needed"),
            };
            call(&org, target, &agent, alpn, &op, &args)
        }
        DevCmd::PutList {
            org,
            addr,
            agent,
            name,
            file,
        } => connected(
            &org,
            Target::Lan(addr),
            &agent,
            Alpn::Admin,
            async |rpc, _| put_list(rpc, name, &file).await,
        ),
        DevCmd::Soft {
            org,
            addr,
            agent,
            name,
            file,
            remove,
        } => {
            let targets = vec![Pk::new(&agent)?];
            let order = async |rpc: &RpcClient, _: &HelloData| {
                let step = match (file, remove) {
                    (Some(file), _) => put_installer(rpc, &file, name).await?,
                    (None, Some(key)) => Step::Remove {
                        key,
                        name,
                        args: None,
                    },
                    (None, None) => bail!("--file or --remove is needed"),
                };
                run_order(rpc, &org, targets, step).await
            };
            connected(&org, Target::Lan(addr), &agent, Alpn::Admin, order)
        }
        DevCmd::Wallpaper {
            org,
            addr,
            agent,
            file,
        } => connected(
            &org,
            Target::Lan(addr),
            &agent,
            Alpn::Session,
            async |rpc, _| put_wallpaper(rpc, &file).await,
        ),
        DevCmd::Applocker {
            mode,
            dev_mode,
            set,
        } => {
            let mode = serde_json::from_value(Value::String(mode))?;
            let xml = build_xml(mode, &[], dev_mode);
            if set {
                return set_applocker(mode, &xml);
            }
            print!("{xml}");
            Ok(())
        }
        DevCmd::Screen {
            org,
            addr,
            agent,
            out,
            demo_s,
        } => connected(
            &org,
            Target::Lan(addr),
            &agent,
            Alpn::Session,
            async |rpc, _| crate::screen::run(rpc, &out, demo_s).await,
        ),
        DevCmd::PublicKey { seed_file } => {
            println!("{}", read_key(seed_file)?.public());
            Ok(())
        }
        DevCmd::CodeTwins => code_twins(),
    }
}

#[cfg(windows)]
fn set_applocker(mode: ApplockerMode, xml: &str) -> Result<()> {
    ensure!(
        std::env::var_os("GITHUB_ACTIONS").is_some(),
        "only for a disposable GitHub Actions machine"
    );
    let file = std::env::temp_dir().join("linor-applocker.xml");
    let before = file.with_extension("before");
    if mode == ApplockerMode::Off {
        linor_win::applocker::clear(&before)?;
    } else {
        linor_win::applocker::apply(xml, &file, &before)?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn set_applocker(_: ApplockerMode, _: &str) -> Result<()> {
    bail!("only on Windows")
}

async fn send_file(rpc: &RpcClient, op: &str, args: &impl Serialize, bytes: &[u8]) -> Result<()> {
    let mut upload = rpc.upload(op, args).await?;
    for chunk in bytes.chunks(256 << 10) {
        if !upload.send(chunk).await? {
            break;
        }
    }
    let _: Value = upload.finish(Duration::from_secs(60)).await?;
    Ok(())
}

async fn put_list(rpc: &RpcClient, name: String, file: &Path) -> Result<()> {
    let bytes = fs::read(file).with_context(|| file.display().to_string())?;
    let args = ListPutArgs {
        name,
        size: bytes.len() as u64,
        sha256: sha256_hex(&bytes),
        count: CategoryList::from_bytes(bytes.clone())?.len() as u64,
    };
    send_file(rpc, "lists.put", &args, &bytes).await?;
    println!("lists.put: {} domains", args.count);
    Ok(())
}

async fn put_wallpaper(rpc: &RpcClient, file: &Path) -> Result<()> {
    let bytes = fs::read(file).with_context(|| file.display().to_string())?;
    let args = Wallpaper {
        sha256: sha256_hex(&bytes),
        size: u32::try_from(bytes.len())?,
        set_ms: now_ms(),
        style: WallpaperStyle::Fill,
        by: "Trial".into(),
    };
    send_file(rpc, "wallpaper.set", &args, &bytes).await?;
    println!("wallpaper.set: {}", args.sha256);
    Ok(())
}

async fn put_installer(rpc: &RpcClient, file: &Path, name: String) -> Result<Step> {
    let bytes = fs::read(file).with_context(|| file.display().to_string())?;
    let kind = detect(&bytes);
    let quiet = quiet_install(kind).context("an unknown installer")?;
    let args = SoftPutArgs {
        sha256: sha256_hex(&bytes),
        size: bytes.len() as u64,
        ext: match kind {
            InstallerKind::Msi => InstallerExt::Msi,
            _ => InstallerExt::Exe,
        },
    };
    send_file(rpc, "soft.put", &args, &bytes).await?;
    Ok(Step::Install {
        sha256: args.sha256,
        ext: args.ext,
        kind,
        args: quiet.into(),
        name,
        version: String::new(),
        ok_codes: Vec::new(),
    })
}

/// A lesson that is on delays the order, so the wait is long.
async fn run_order(rpc: &RpcClient, org: &Path, targets: Vec<Pk>, step: Step) -> Result<()> {
    let order = SoftJob {
        job_id: Uuid::new_v4(),
        issued_ms: now_ms(),
        targets,
        steps: vec![step],
    };
    let doc = sign_doc(
        DocKind::SoftJob,
        &order,
        &read_key(org.join(ORG_KEY))?,
        None,
    )?;
    let _: SoftJobInfo = rpc.call("soft.run", &json!({ "doc": doc })).await?;
    for _ in 0..150 {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let list: SoftJobsData = rpc.call("soft.jobs", &json!({})).await?;
        let job = list.jobs.into_iter().find(|j| j.job_id == order.job_id);
        if let Some(job) = job.filter(|j| j.state.is_over()) {
            println!("soft: {}", serde_json::to_string(&job)?);
            return Ok(());
        }
    }
    bail!("the order is not over")
}

/// Birthday search over 32-bit codes: about a hundred thousand keys are enough.
fn code_twins() -> Result<()> {
    let mut seen: HashMap<String, KeyPair> = HashMap::new();
    loop {
        let key = KeyPair::generate()?;
        if let Some(twin) = seen.insert(key.public().pc_code(), key.clone()) {
            println!("{}\n{}", *twin.seed_hex(), *key.seed_hex());
            return Ok(());
        }
    }
}

fn org_new(out: &Path) -> Result<()> {
    ensure!(
        !out.join(ORG_KEY).exists(),
        "{} already holds an organization",
        out.display()
    );
    fs::create_dir_all(out)?;
    let org = KeyPair::generate()?;
    let teacher = KeyPair::generate()?;
    let recovery = KeyPair::generate()?;
    let now = now_ms();
    let permit = PermitDoc {
        admin_pk: None,
        serial: Uuid::new_v4(),
        holder_pk: teacher.public(),
        holder_name: "Dev Teacher".into(),
        roles: vec![Role::Teacher, Role::Admin],
        rooms: vec!["*".into()],
        net: true,
        not_before_ms: now - 86_400_000,
        not_after_ms: now + 315_360_000_000,
    };
    let room = RoomDoc {
        org_pk: org.public(),
        org_name: "Dev Org".into(),
        room_id: Uuid::new_v4(),
        room_name: "Dev Room".into(),
        relay_url: None,
        created_ms: now,
        issued_ms: 0,
        recovery_pk: Some(recovery.public()),
    };
    fs::write(out.join(ORG_KEY), org.seed_hex())?;
    fs::write(out.join(TEACHER_KEY), teacher.seed_hex())?;
    fs::write(out.join(RECOVERY_KEY), recovery.seed_hex())?;
    let permit = sign_doc(DocKind::Permit, &permit, &org, None)?;
    fs::write(out.join(PERMIT), serde_json::to_vec_pretty(&permit)?)?;
    let room = sign_doc(DocKind::Room, &room, &org, None)?;
    fs::write(out.join(ROOM), serde_json::to_vec_pretty(&room)?)?;
    println!(
        "created {ORG_KEY}, {TEACHER_KEY}, {RECOVERY_KEY}, {PERMIT}, {ROOM} in {}",
        out.display()
    );
    Ok(())
}

fn read_key(path: PathBuf) -> Result<KeyPair> {
    let text = fs::read_to_string(&path).with_context(|| path.display().to_string())?;
    Ok(KeyPair::from_seed_hex(&text)?)
}

fn read_doc(path: PathBuf) -> Result<SignedDoc> {
    let bytes = fs::read(&path).with_context(|| path.display().to_string())?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn membership(org: &Path, agent: &str, name: &str) -> Result<()> {
    ensure!(valid_pc_name(name), "invalid computer name: {name}");
    let room = read_doc(org.join(ROOM))?.verified_room()?;
    let payload = MembershipDoc {
        room_id: room.room_id,
        agent_pk: Pk::new(agent)?,
        pc_name: name.to_owned(),
        approved_ms: now_ms(),
    };
    print_signed(org, DocKind::Membership, &payload)
}

fn print_signed(org: &Path, kind: DocKind, payload: &impl Serialize) -> Result<()> {
    let doc = sign_doc(kind, payload, &read_key(org.join(ORG_KEY))?, None)?;
    println!("{}", serde_json::to_string(&doc)?);
    Ok(())
}

fn policy(org: &Path, file: &Path, room_id: Uuid, serial: u64) -> Result<()> {
    let bytes = fs::read(file).with_context(|| file.display().to_string())?;
    let settings: PolicySettings =
        serde_json::from_slice(&bytes).with_context(|| file.display().to_string())?;
    let payload = BasePolicy {
        format: needed_format(&settings),
        lists: Default::default(),
        serial,
        room_id,
        issued_ms: now_ms(),
        settings,
    };
    payload.validate()?;
    print_signed(org, DocKind::PolicyBase, &payload)
}

fn call(org: &Path, target: Target, agent: &str, alpn: Alpn, op: &str, args: &str) -> Result<()> {
    let args: Value = match args.strip_prefix('@') {
        Some(file) => serde_json::from_slice(&fs::read(file).context(file.to_owned())?)?,
        None => serde_json::from_str(args).context("--args is not JSON")?,
    };
    connected(org, target, agent, alpn, async |rpc, hello| {
        println!("hello: {}", serde_json::to_string_pretty(hello)?);
        if op == "hello" {
            return Ok(());
        }
        match rpc.call::<Value>(op, &args).await {
            Ok(data) => println!("{op}: {}", serde_json::to_string_pretty(&data)?),
            Err(RpcError::Remote { code, msg, extra }) => {
                println!("{op}: error {} ({msg}) {extra:?}", code.as_str());
            }
            Err(e) => return Err(e.into()),
        }
        Ok(())
    })
}

enum Target {
    Lan(SocketAddr),
    /// Address of the relay.
    Net(String),
}

/// Connects as the teacher, sends `hello` and runs `work`.
fn connected(
    org: &Path,
    target: Target,
    agent: &str,
    alpn: Alpn,
    work: impl AsyncFnOnce(&RpcClient, &HelloData) -> Result<()>,
) -> Result<()> {
    let teacher = read_key(org.join(TEACHER_KEY))?;
    let permit = read_doc(org.join(PERMIT))?;
    let agent = Pk::new(agent)?;
    let seed = teacher.seed();
    let alpn = match alpn {
        Alpn::Session => ALPN_SESSION,
        Alpn::Admin => ALPN_ADMIN,
    };
    tokio::runtime::Runtime::new()?.block_on(async {
        let (endpoint, addr) = match &target {
            Target::Lan(addr) => (
                build_lan_endpoint(&seed, 0).await?,
                lan_addr(&agent, *addr)?,
            ),
            Target::Net(relay) => {
                let endpoint = build_net_endpoint(&seed, 0, relay).await?;
                (endpoint, net_addr(&agent, relay)?)
            }
        };
        let rpc = RpcClient::connect(&endpoint, addr, alpn).await?;
        let hello = HelloArgs {
            permit,
            app_ver: env!("CARGO_PKG_VERSION").into(),
            lang: linor_core::consts::DEFAULT_LANG.into(),
        };
        let hello: HelloData = rpc.call("hello", &hello).await?;
        let result = work(&rpc, &hello).await;
        rpc.close();
        endpoint.close().await;
        result
    })
}

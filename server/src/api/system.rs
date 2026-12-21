//! Host and process figures for the server monitor page.

use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};

use axum::extract::State;
use serde::Serialize;
use sysinfo::{Disks, ProcessesToUpdate, System};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    error::{ApiResult, AppError, ok},
    state::AppState,
};

static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

pub fn routes() -> OpenApiRouter<AppState> {
    LazyLock::force(&STARTED);
    OpenApiRouter::new().routes(routes!(server_info))
}

#[derive(Serialize, ToSchema)]
pub struct HostInfo {
    pub hostname: Option<String>,
    pub os: Option<String>,
    pub os_version: Option<String>,
    pub kernel: Option<String>,
    pub arch: String,
    /// Seconds since the machine booted.
    pub uptime_secs: u64,
    /// 1, 5 and 15 minute load averages (zero on Windows).
    pub load_average: [f64; 3],
}

#[derive(Serialize, ToSchema)]
pub struct CpuInfo {
    pub brand: String,
    /// Logical cores.
    pub cores: usize,
    /// Overall usage, 0–100.
    pub usage: f32,
    /// Usage per logical core, 0–100.
    pub per_core: Vec<f32>,
}

#[derive(Serialize, ToSchema)]
pub struct MemoryInfo {
    /// Bytes.
    pub total: u64,
    pub used: u64,
    pub swap_total: u64,
    pub swap_used: u64,
}

#[derive(Serialize, ToSchema)]
pub struct DiskInfo {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    /// Bytes.
    pub total: u64,
    pub available: u64,
}

#[derive(Serialize, ToSchema)]
pub struct ProcessInfo {
    pub pid: u32,
    pub version: String,
    /// Resident memory in bytes.
    pub memory: u64,
    /// CPU usage of this process, 0–100 per core.
    pub cpu_usage: f32,
    /// Seconds since this server started.
    pub uptime_secs: u64,
    pub database: String,
}

#[derive(Serialize, ToSchema)]
pub struct ServerInfo {
    pub host: HostInfo,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub disks: Vec<DiskInfo>,
    pub process: ProcessInfo,
    /// Configuration an operator should fix (e.g. `CODEGEN_ROOT` on a deployed server).
    pub warnings: Vec<String>,
}

/// Server status: host, CPU, memory, disks and this process
#[utoipa::path(get, path = "/system/server", tag = "system", security(("bearer" = [])),
    responses((status = 200, body = ServerInfo)))]
async fn server_info(State(state): State<AppState>) -> ApiResult<ServerInfo> {
    let database = format!("{:?}", state.db.get_database_backend());
    let warnings: Vec<String> =
        crate::codegen::write_warning(state.codegen_root.as_deref().map(|r| r.as_path())).into_iter().collect();
    // CPU usage is a difference between two samples, so this sleeps briefly: keep it off the async workers.
    let mut info = tokio::task::spawn_blocking(move || collect(database))
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))??;
    info.warnings = warnings;
    ok(info)
}

fn collect(database: String) -> anyhow::Result<ServerInfo> {
    let pid = sysinfo::get_current_pid().ok();
    let mut sys = System::new()?;
    let refresh_procs = |sys: &mut System| {
        if let Some(pid) = pid {
            sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        }
    };
    sys.refresh_cpu_usage();
    refresh_procs(&mut sys);
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.max(Duration::from_millis(200)));
    sys.refresh_cpu_usage();
    refresh_procs(&mut sys);
    sys.refresh_memory();

    let load = System::load_average().map_or([0.0; 3], |l| [l.one, l.five, l.fifteen]);
    let process = pid.and_then(|p| sys.process(p));
    let mut disks: Vec<DiskInfo> = Disks::new_with_refreshed_list()?
        .iter()
        .filter(|d| d.total_space() > 0)
        .map(|d| DiskInfo {
            name: d.name().to_string_lossy().into_owned(),
            mount_point: d.mount_point().to_string_lossy().into_owned(),
            file_system: d.file_system().to_string_lossy().into_owned(),
            total: d.total_space(),
            available: d.available_space(),
        })
        .collect();
    disks.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));

    Ok(ServerInfo {
        host: HostInfo {
            hostname: System::host_name().ok(),
            os: System::name().ok(),
            os_version: System::os_version().ok(),
            kernel: System::kernel_version().ok(),
            arch: System::cpu_arch(),
            uptime_secs: System::uptime().unwrap_or(0),
            load_average: load,
        },
        cpu: CpuInfo {
            brand: sys.cpus().first().map(|c| c.brand().trim().to_owned()).unwrap_or_default(),
            cores: sys.cpus().len(),
            usage: sys.global_cpu_usage(),
            per_core: sys.cpus().iter().map(|c| c.usage()).collect(),
        },
        memory: MemoryInfo {
            total: sys.total_memory(),
            used: sys.used_memory(),
            swap_total: sys.total_swap(),
            swap_used: sys.used_swap(),
        },
        disks,
        process: ProcessInfo {
            pid: pid.map_or(0, |p| p.as_u32()),
            version: env!("CARGO_PKG_VERSION").into(),
            memory: process.map_or(0, |p| p.memory()),
            cpu_usage: process.map_or(0.0, |p| p.cpu_usage()),
            uptime_secs: STARTED.elapsed().as_secs(),
            database,
        },
        warnings: Vec::new(),
    })
}

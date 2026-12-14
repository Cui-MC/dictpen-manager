//! 命令行模式。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};

use crate::adb::Adb;
use crate::config::{AppDb, Config};
use crate::model::{self, Device, DeviceInfo};

pub fn run(args: &[String]) {
    if let Err(e) = dispatch(args) {
        eprintln!("错误: {e:#}");
        std::process::exit(1);
    }
}

fn dispatch(args: &[String]) -> Result<()> {
    let cmd = args[0].as_str();
    let adb = Adb::detect().ok_or_else(|| anyhow!("未找到 adb，请安装 platform-tools 或设置 ADB_PATH"))?;
    let cfg = Config::load();

    match cmd {
        "devices" | "ls" => {
            let devs = adb.devices()?;
            if devs.is_empty() {
                println!("没有检测到设备。");
            }
            for d in devs {
                println!(
                    "{}\t{:<12}\t{}",
                    d.serial,
                    d.state,
                    d.model.clone().unwrap_or_default()
                );
            }
            Ok(())
        }
        "info" => {
            let dev = pick_device(&adb, &cfg, args.get(1))?;
            let info = DeviceInfo::collect(&adb, &dev.serial);
            print_info(&dev, &info);
            Ok(())
        }
        "apps" => {
            let dev = pick_device(&adb, &cfg, args.get(1))?;
            let db = AppDb::load();
            let apps = list_apps(&adb, &dev.serial)?;
            if apps.is_empty() {
                println!("没有已安装的小程序。");
            }
            for a in apps {
                let name = db.name_of(&a.appid).unwrap_or_else(|| "—".into());
                println!("{}\t{}\t{}", a.appid, name, a.modified);
            }
            Ok(())
        }
        "install" => {
            let file = args.get(1).ok_or_else(|| anyhow!("用法: dictpen install <file.amr>"))?;
            let dev = pick_device(&adb, &cfg, args.get(2))?;
            let appid = install_amr(&adb, &dev.serial, Path::new(file))?;
            println!("安装完成，appid = {}", appid);
            Ok(())
        }
        "uninstall" => {
            let appid = args.get(1).ok_or_else(|| anyhow!("用法: dictpen uninstall <appid>"))?;
            let dev = pick_device(&adb, &cfg, args.get(2))?;
            let out = adb.shell(&dev.serial, &["miniapp_cli", "uninstall", appid], Duration::from_secs(60))?;
            println!("{}", out.text());
            AppDb::load().forget(appid);
            Ok(())
        }
        "start" => {
            let appid = args.get(1).ok_or_else(|| anyhow!("用法: dictpen start <appid> [page]"))?;
            let dev = pick_device(&adb, &cfg, args.get(3))?;
            let page = args.get(2);
            let mut cmd: Vec<String> = vec![
                "miniapp_cli".to_string(),
                "start".to_string(),
                appid.clone(),
            ];
            if let Some(p) = page {
                cmd.push(format!("--{}", p.trim_start_matches("--")));
            }
            let cmd_ref: Vec<&str> = cmd.iter().map(String::as_str).collect();
            let out = adb.shell(&dev.serial, &cmd_ref, Duration::from_secs(60))?;
            println!("{}", out.text());
            Ok(())
        }
        "screenshot" => {
            let out_path = args.get(1).ok_or_else(|| anyhow!("用法: dictpen screenshot <out.png>"))?;
            let dev = pick_device(&adb, &cfg, args.get(2))?;
            let bytes = capture(&adb, &dev.serial)?;
            crate::adb::write_file(Path::new(out_path), &bytes)?;
            println!("已保存截图: {} ({} 字节)", out_path, bytes.len());
            Ok(())
        }
        "unlock" => {
            let dev = pick_device(&adb, &cfg, None)?;
            // `unlock <密码>`：设备重启后 /tmp 清空，必须用密码走 `adb shell auth`。
            if let Some(password) = args.get(1) {
                let out = adb.shell_auth(&dev.serial, password, Duration::from_secs(30))?;
                if adb.is_shell_unlocked(&dev.serial)? {
                    println!("已解锁：复合命令可正常执行（重启后失效）。");
                } else {
                    bail!("解锁失败：密码不正确（{}）", out.text().trim());
                }
            } else {
                let out = adb.unlock_shell(&dev.serial)?;
                if adb.is_shell_unlocked(&dev.serial)? {
                    println!("已解锁：复合命令可正常执行（重启后失效）。");
                } else {
                    bail!(
                        "设备重启后需要密码解锁，请用 `dictpen unlock <密码>`（当前输出: {}）",
                        out.text().trim()
                    );
                }
            }
            Ok(())
        }
        "shell" => {
            if args.len() < 2 {
                bail!("用法: dictpen shell <命令...>");
            }
            let dev = pick_device(&adb, &cfg, None)?;
            let line = args[1..].join(" ");
            let out = adb.shell_line(&dev.serial, &line, Duration::from_secs(120))?;
            print!("{}", out.text());
            Ok(())
        }
        "files" => {
            let path = args.get(1).map(|s| s.as_str()).unwrap_or("/userdisk");
            let dev = pick_device(&adb, &cfg, args.get(2))?;
            let (entries, _raw) = model::list_dir(&adb, &dev.serial, path)?;
            for e in &entries {
                let kind = if e.is_dir { "d" } else if e.is_link { "l" } else { "-" };
                println!("{}\t{:>10}\t{}", kind, e.size_human(), e.name);
            }
            Ok(())
        }
        "logs" => {
            let dev = pick_device(&adb, &cfg, args.get(2))?;
            match args.get(1).map(|s| s.as_str()) {
                None | Some("list") => {
                    let (entries, _) = model::list_dir(&adb, &dev.serial, model::paths::LOG_DIR)?;
                    for e in entries {
                        println!("{}\t{}", e.size_human(), e.name);
                    }
                }
                Some(name) => {
                    let path = format!("{}/{}", model::paths::LOG_DIR, name);
                    let out = adb.shell(&dev.serial, &["tail", "-n", "400", &path], Duration::from_secs(30))?;
                    print!("{}", out.text());
                }
            }
            Ok(())
        }
        "capture" => {
            let dev = pick_device(&adb, &cfg, args.get(1))?;
            let out = adb.shell(&dev.serial, &["miniapp_cli", "capture", model::paths::CAPTURE_TMP], Duration::from_secs(60))?;
            println!("{}", out.text());
            Ok(())
        }
        other => bail!("未知命令: {}（可用: devices/info/apps/install/uninstall/start/screenshot/files/unlock/shell/logs/capture）", other),
    }
}

pub fn pick_device(adb: &Adb, cfg: &Config, explicit: Option<&String>) -> Result<Device> {
    let devs = adb.devices()?;
    if let Some(serial) = explicit {
        return devs
            .into_iter()
            .find(|d| &d.serial == serial)
            .ok_or_else(|| anyhow!("设备 {serial} 不在线"));
    }
    if let Some(serial) = &cfg.serial {
        if let Some(d) = devs.iter().find(|d| &d.serial == serial && d.is_online()) {
            return Ok(d.clone());
        }
    }
    let mut online: Vec<Device> = devs.into_iter().filter(|d| d.is_online()).collect();
    match online.len() {
        1 => Ok(online.remove(0)),
        0 => bail!("没有在线设备，请先连接词典笔（USB 或 adb connect）"),
        _ => bail!("检测到多个在线设备，请用参数指定序列号"),
    }
}

pub fn print_info(dev: &Device, info: &DeviceInfo) {
    println!("设备      : {} ({})", dev.label(), dev.state);
    println!("主机名    : {}", info.hostname);
    println!("系统      : {}", info.os_release.lines().next().unwrap_or(""));
    println!("内核      : {}", info.uname);
    println!("板卡      : {}", info.board);
    println!("运行时长  : {}", info.uptime);
    println!("设备时间  : {}", info.local_date);
    println!("内存      : {}", info.mem_line());
    println!("电量      : {}% {}", info.battery_capacity, info.battery_status);
    println!("背光      : {} / {}", info.backlight, info.backlight_max);
    println!("IPv4      : {}", info.ipv4);
    println!("WiFi      : {}", info.wifi_ssid);
    println!("shell 解锁: {}", if info.shell_unlocked { "是" } else { "否" });
    println!("存储:");
    for s in &info.storage {
        println!(
            "  {:<20} {:>8} 已用 {:>6} 可用 {:>6} {}",
            s.mount, s.size, s.used, s.available, s.use_percent
        );
    }
}

pub fn list_apps(adb: &Adb, serial: &str) -> Result<Vec<model::MiniApp>> {
    let out = adb.shell(serial, &["ls", "-la", model::paths::PKG_DIR], Duration::from_secs(20))?;
    if !out.success && out.stdout.trim().is_empty() {
        return Ok(Vec::new());
    }
    Ok(model::parse_installed_apps(&out.stdout))
}

/// 安装 .amr：推送到 /userdisk 后调用 miniapp_cli install，并用前后目录差集推断 appid。
pub fn install_amr(adb: &Adb, serial: &str, local: &Path) -> Result<String> {
    if !local.is_file() {
        bail!("文件不存在: {}", local.display());
    }
    let meta = std::fs::metadata(local)?;
    let file_name = local
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "app.amr".into());
    let remote_name = crate::adb::sanitize_remote_name(&file_name);
    let remote = format!("/userdisk/{remote_name}");

    let before: BTreeSet<String> = list_apps(adb, serial)?.into_iter().map(|a| a.appid).collect();

    let push = adb.push(serial, local, &remote)?;
    if !push.success {
        bail!("推送失败: {}", push.text());
    }
    let out = adb.shell(serial, &["miniapp_cli", "install", &remote], Duration::from_secs(300))?;
    if !out.success {
        bail!("安装失败: {}", out.text());
    }
    println!("{}", out.text());

    let after = list_apps(adb, serial)?;
    let new_ids: Vec<String> = after
        .iter()
        .map(|a| a.appid.clone())
        .filter(|id| !before.contains(id))
        .collect();

    if let Some(appid) = new_ids.first() {
        let mut db = AppDb::load();
        let name = file_name
            .trim_end_matches(".amr")
            .trim_end_matches(".AMR")
            .to_string();
        db.record(appid, &name, &remote_name, meta.len());
        db.save()?;
        Ok(appid.clone())
    } else {
        Ok("（未能推断 appid，安装输出见上）".into())
    }
}

/// 截图：miniapp_cli capture 到设备临时文件，再拉回内存。
pub fn capture(adb: &Adb, serial: &str) -> Result<Vec<u8>> {
    let out = adb.shell(
        serial,
        &["miniapp_cli", "capture", model::paths::CAPTURE_TMP],
        Duration::from_secs(60),
    )?;
    if !out.success {
        bail!("截图命令失败: {}", out.text());
    }
    // 注意：不能用 %TEMP% 中转——沙箱下子进程无法写系统临时目录。
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let tmp = dir.join(format!(".dictpen_capture_{}.png", std::process::id()));
    let pull = adb.pull(serial, model::paths::CAPTURE_TMP, &tmp)?;
    if !pull.success {
        bail!("拉取截图失败: {}", pull.text());
    }
    let bytes = std::fs::read(&tmp)?;
    let _ = std::fs::remove_file(&tmp);
    Ok(bytes)
}

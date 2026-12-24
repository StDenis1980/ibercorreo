//! Memory and undo probe for a big mailbox: `cargo run --release -p ibercorreo-store --example memprobe -- 150000 [store-file]`. With a store file that does not exist yet the probe writes it there and keeps it; run again with the same file to load it alone and read the memory an app start needs.
//!
//! Builds N synthetic messages in one folder, saves and reloads the store (as the app starts
//! with it), then prints the process's resident memory at each step, the time of one undo
//! snapshot (a clone of the store) and what a change after 50 snapshots costs. Linux only for
//! the memory numbers (`/proc/self/status`); elsewhere they read 0.

use std::time::Instant;

use ibercorreo_core::AccountId;
use ibercorreo_core::FolderRole;
use ibercorreo_store::Store;

fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find_map(|l| l.strip_prefix("VmRSS:").and_then(|v| v.split_whitespace().next().and_then(|n| n.parse::<u64>().ok()))))
        .map_or(0, |kb| kb / 1024)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let n: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(150_000);
    // A second argument names a store file left by an earlier run (`keep`): only load it, so the
    // memory is that of an app starting with this mailbox.
    let existing = std::env::args().nth(2).map(std::path::PathBuf::from);
    println!("start: {} MB", rss_mb());
    if let Some(path) = existing.as_deref().filter(|p| p.exists()) {
        let t = Instant::now();
        let store = Store::load(path)?;
        println!("loaded in {:?}: {} MB for {} messages", t.elapsed(), rss_mb(), store.all_messages().count());
        return Ok(());
    }
    let mut store = Store::new();
    let inbox = store.folder_by_role(AccountId(0), FolderRole::Inbox)?;
    let archive = store.folder_by_role(AccountId(0), FolderRole::Archive)?;
    let t = Instant::now();
    for i in 0..n {
        let raw = format!(
            "From: Ana {i} <ana{i}@example.org>\r\nTo: denys@example.org\r\nSubject: Message number {i} about the quarterly plan\r\nDate: Thu, 22 Oct 2026 09:00:00 +0000\r\nMessage-ID: <{i}@example.org>\r\n{}\r\n{}\r\n",
            // Every third message answers the one before it, so threads of two or three exist.
            if i % 3 != 0 { format!("In-Reply-To: <{}@example.org>\r\nReferences: <{}@example.org>\r\n", i - 1, i - 1) } else { String::new() },
            "Some text of the message. ".repeat(40)
        );
        let m = store.parse_mail(raw.as_bytes(), inbox)?;
        store.add_message(m)?;
    }
    println!("built {n} messages in {:?}: {} MB", t.elapsed(), rss_mb());

    let path = existing.unwrap_or_else(|| std::env::temp_dir().join(format!("memprobe-{}", std::process::id())).join("store.json"));
    let dir = path.parent().ok_or("no folder")?.to_path_buf();
    std::fs::create_dir_all(&dir)?;
    let keep_files = std::env::args().nth(2).is_some();
    let t = Instant::now();
    store.save(&path)?;
    println!("saved in {:?}: {} MB", t.elapsed(), rss_mb());
    drop(store);
    let t = Instant::now();
    let mut store = Store::load(&path)?;
    println!("loaded in {:?}: {} MB (headers only; text stays on disk)", t.elapsed(), rss_mb());

    // The message list groups a folder's mail into conversations (every time the list changes).
    let all: Vec<&ibercorreo_core::Message> = store.all_messages().collect();
    let t = Instant::now();
    let groups = ibercorreo_core::mail::conversations(&all);
    println!("{} conversations from {} messages in {:?}: {} MB", groups.len(), all.len(), t.elapsed(), rss_mb());
    drop(groups);
    drop(all);

    let t = Instant::now();
    let snapshot = store.clone();
    println!("one undo snapshot (clone) in {:?}: {} MB", t.elapsed(), rss_mb());
    let mut keep = vec![snapshot];
    let t = Instant::now();
    for _ in 1..50 {
        keep.push(store.clone());
    }
    println!("50 snapshots in {:?}: {} MB", t.elapsed(), rss_mb());

    let id = store.all_messages().next().map(|m| m.id).ok_or("no messages")?;
    let t = Instant::now();
    store.message_mut(id)?.seen = true;
    println!("flag one message with 50 snapshots held: {:?}", t.elapsed());
    let t = Instant::now();
    store.move_message(id, archive)?;
    println!("move one message: {:?}", t.elapsed());
    let ids: Vec<_> = store.all_messages().take(1000).map(|m| m.id).collect();
    let t = Instant::now();
    for id in ids {
        store.message_mut(id)?.flagged = true;
    }
    println!("flag 1000 messages with 50 snapshots held: {:?}: {} MB", t.elapsed(), rss_mb());
    if !keep_files {
        let _ = std::fs::remove_dir_all(&dir);
    }
    Ok(())
}

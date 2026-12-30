//! DT-09 exercises identical controls with a typed path and the system file chooser.
use crate::usage::Controls;
use std::path::Path;

pub fn given_record(ui: &mut impl Controls, portable: bool) {
    if portable {
        ui.input("可攜 namespace", "clinic");
        ui.click("開啟可攜紀錄");
        ui.click("建立可攜工作");
    } else {
        ui.click("建立人工紀錄");
    }
    ui.input("工作識別碼", "audit");
    ui.input(
        "紀錄標題",
        if portable {
            "可攜盤點"
        } else {
            "人工盤點"
        },
    );
    ui.input("工作目標", "核對原始公告");
    ui.input("授權範圍", "院方");
    if portable {
        ui.input("來源倉庫", "local");
        ui.input("來源分支", "main");
        ui.input("來源提交", "r1");
    } else {
        ui.input("負責技能", "ops");
    }
    ui.input("下一步", "核對");
    ui.input("接手人", "audit");
    ui.click("確認新增紀錄");
}

pub fn export<C: Controls>(
    ui: &mut C,
    attachment: &Path,
    destination: &Path,
    pick: impl Fn(&mut C, &str, &Path),
) {
    ui.click("工作紀錄");
    given_record(ui, true);
    ui.click("新增證據");
    ui.input("核對方式", "逐頁查驗");
    ui.input("檢查結果", "可讀");
    ui.input("作業環境", "Linux");
    ui.click("通過");
    pick(ui, "附加檔案", attachment);
    ui.click("確認新增證據");
    ui.sees("逐頁查驗");
    ui.click("新增交接");
    ui.input("下一步", "請重查");
    ui.input("接手人", "QA");
    ui.input("限制", "僅限本機");
    ui.click("確認新增交接");
    ui.sees("交接給 QA");
    ui.click("匯出套件");
    pick(ui, "匯出位置", destination);
    ui.click("確認匯出");
    ui.sees("已匯出 · 截止序號 3");
}

pub fn restore<C: Controls>(
    ui: &mut C,
    destination: &Path,
    saved: &Path,
    pick: impl Fn(&mut C, &str, &Path),
    after_cancel: impl Fn(&mut C),
) {
    ui.click("工作紀錄");
    ui.input("可攜 namespace", "clinic");
    ui.click("開啟可攜紀錄");
    for round in 0..2 {
        ui.click("預檢與還原");
        pick(ui, "來源套件路徑", destination);
        ui.click("預檢套件");
        ui.sees("截止序號 3");
        ui.sees("新綁定");
        ui.sees("附件 1");
        if round == 0 {
            ui.click("取消並返回");
            after_cancel(ui);
        } else {
            ui.click("確認還原到此產品");
        }
    }
    ui.sees("可攜盤點 · audit");
    ui.click("另存附件");
    pick(ui, "附件另存位置", saved);
    ui.click("核對並另存");
    ui.sees("已驗證並另存 5 位元組");
}

use serde::Serialize;
use serde_json::json;
use sprint_sources::{Draft, Item, Profile, Result, Selection, WorkItemFilter};
use std::{
    collections::HashMap,
    env,
    io::{self, Write},
    process::ExitCode,
};

const HELP:&str = "wb-sprint profile | templates | iterations | show <id>
wb-sprint board [iteration-id] | portfolio  [--area <path>] [--assignee <name>] [--type <type>]
wb-sprint preview <id> [--template be] [--assign <account>] [--area <path>] [--iteration <path>] [--only dev,test]
wb-sprint apply <id> --confirm <confirmation> [與 preview 相同的選項]
各命令可加 --profile <本機資料夾> 或 --diagnostics。預設離線模擬。請在 Windows 桌面版設定連線，切勿傳入 PAT。";
const USAGE: &str = "參數錯誤。請執行 wb-sprint --help。";

fn print(value: &impl Serialize) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}

fn run(args: Vec<String>) -> Result<u8> {
    if args.is_empty() || matches!(args.as_slice(),[flag] if flag=="--help" || flag=="help") {
        println!("{HELP}");
        return Ok(0);
    }
    let mut positional = vec![];
    let mut options = HashMap::new();
    let mut diagnostics = false;
    let mut iter = args.iter().map(String::as_str);
    while let Some(arg) = iter.next() {
        if arg == "--diagnostics" && !diagnostics {
            diagnostics = true;
        } else if arg.starts_with("--") {
            let value = iter.next().filter(|s| !s.starts_with("--")).ok_or(USAGE)?;
            if options.insert(arg, value).is_some() {
                return Err(USAGE.into());
            }
        } else {
            positional.push(arg)
        }
    }
    let path = options.remove("--profile").map(Into::into);
    let mut task = None;
    let mut confirmation = None;
    if let [command @ ("preview" | "apply"), _] = positional.as_slice() {
        if *command == "apply" {
            confirmation = Some(
                options
                    .remove("--confirm")
                    .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                    .ok_or("請先預覽，再提供完整的 --confirm 確認碼。")?,
            );
        }
        task = Some(Draft::Template {
            id: options.remove("--template").unwrap_or("be").into(),
            selection: Selection {
                assigned_to: options.remove("--assign").map(Into::into),
                iteration: options.remove("--iteration").map(Into::into),
                area: options.remove("--area").map(Into::into),
                only: options
                    .remove("--only")
                    .map(|s| s.split(',').map(|k| k.trim().to_owned()).collect()),
            },
        });
    }
    let mut filters = WorkItemFilter::default();
    if matches!(
        positional.as_slice(),
        ["board"] | ["board", _] | ["portfolio"]
    ) {
        filters.area = options.remove("--area").unwrap_or_default().trim().into();
        filters.assignee = options
            .remove("--assignee")
            .unwrap_or_default()
            .trim()
            .into();
        filters.kind = options.remove("--type").unwrap_or_default().trim().into();
    }
    let mut filter = |rows: &mut Vec<Item>| {
        if filters.active() {
            filters.index(rows);
            rows.retain(filters.predicate());
        }
    };
    if !options.is_empty() {
        return Err(USAGE.into());
    }
    let profile = Profile::open(path)?;
    match positional.as_slice() {
        ["profile"] => print(
            &json!({"folder":profile.folder(),"templatePath":profile.template_path(),"azure":profile.settings()?}),
        )?,
        ["templates"] => print(&profile.templates()?)?,
        ["iterations"]
        | ["portfolio"]
        | ["board"]
        | ["board", _]
        | ["show" | "preview" | "apply", _] => {
            let mut connection = profile.connection()?;
            connection.diagnostics(diagnostics);
            let mut source = connection.open()?;
            match positional[0] {
                "iterations" => print(&source.iterations()?)?,
                "board" => {
                    let mut board = source.board(positional.get(1).copied())?.0;
                    filter(&mut board.items);
                    print(&board)?;
                }
                "portfolio" => {
                    let mut items = source.portfolio()?;
                    filter(&mut items);
                    print(&json!({"scope":source.scope,"items":items}))?;
                }
                _ => {
                    let id = positional[1]
                        .parse::<u32>()
                        .map_err(|_| "請輸入正整數單號。")?;
                    if let Some(draft) = task {
                        if let Some(confirmation) = confirmation {
                            let results = source.apply(id, &draft, confirmation)?;
                            let success = results.iter().all(|r| r.succeeded());
                            print(&json!({"scope":source.scope,"parentId":id,"results":results}))?;
                            if !success {
                                return Ok(2);
                            }
                        } else {
                            print(&source.preview(id, &draft)?)?
                        }
                    } else {
                        let parent = source.inspect(id)?;
                        print(&json!({"scope":source.scope,"parent":parent}))?
                    }
                }
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(0)
}

fn main() -> ExitCode {
    let args: std::result::Result<Vec<_>, _> = env::args_os()
        .skip(1)
        .map(|a| a.into_string().map_err(|_| USAGE.into()))
        .collect();
    match args.and_then(run) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            let _ = print(&error);
            ExitCode::FAILURE
        }
    }
}

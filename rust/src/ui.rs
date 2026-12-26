use super::*;
use desktop::*;
use jobs::{Notifications, Run};
use ports::{Listener, Stats};
use std::time::Instant;
use view::*;
use windows_sys::Win32::{
    System::{
        Com::*,
        SystemServices::{SS_LEFTNOWORDWRAP, SS_NOPREFIX},
        Threading::*,
    },
    UI::{Controls::*, Input::KeyboardAndMouse::*},
};

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Home,
    Monitor,
    Settings,
    Edit,
    Logs,
}

struct App {
    h: HWND,
    base: PathBuf,
    config: PathBuf,
    apps: Vec<Project>,
    jobs: HashMap<String, Run>,
    finished: HashMap<String, String>,
    notify: Option<Notifications>,
    tray: bool,
    page: Page,
    loaded: bool,
    selected: Option<usize>,
    rows: Vec<usize>,
    lines: Vec<String>,
    editing: Option<usize>,
    ports: Vec<Listener>,
    stats: HashMap<u32, (Stats, Instant, String)>,
    log: Option<usize>,
    task: bool,
    filter: usize,
    installed: bool,
    pending: Option<update::Pending>,
    available: Option<update::Version>,
}
impl App {
    fn new(h: HWND, base: PathBuf) -> Result<Self> {
        let config = base.join("data/config.json");
        let apps = if config.try_exists()? {
            store::read(&config, false)?
        } else {
            vec![]
        };
        Ok(Self {
            installed: update::installed(&base),
            pending: None,
            available: None,
            h,
            base,
            config,
            apps,
            jobs: HashMap::new(),
            finished: HashMap::new(),
            notify: None,
            tray: false,
            loaded: false,
            page: Page::Home,
            selected: None,
            rows: vec![],
            lines: vec![],
            editing: None,
            ports: vec![],
            stats: HashMap::new(),
            log: None,
            task: false,
            filter: 0,
        })
    }
    fn init(&mut self) -> Result<()> {
        let h = self.h;
        for (id, s) in [
            (1, "启动台"),
            (90, "收起到托盘"),
            (81, "全部"),
            (82, "运行中"),
            (83, "未启动"),
            (2, "服务监控"),
            (3, "设置"),
            (10, "新建项目"),
            (11, "刷新"),
            (20, "启动"),
            (21, "停止"),
            (22, "重启"),
            (23, "日志"),
            (24, "编辑"),
            (25, "删除"),
            (26, "打开"),
            (30, "打开地址"),
            (31, "加入启动台"),
            (32, "处理占用"),
            (40, "保存项目"),
            (41, "取消"),
            (42, "选择目录"),
            (43, "选择脚本"),
            (44, "长期服务"),
            (50, "导入配置"),
            (51, "登录自启"),
            (52, "打开目录"),
            (53, "检查更新"),
            (55, "退出程序"),
            (61, "返回启动台"),
            (62, "刷新日志"),
            (63, "打开日志文件"),
        ] {
            button(h, id, s)?;
        }
        for (id, s, f) in [
            (5, "", 2),
            (9, "", 0),
            (70, "名称", 0),
            (71, "工作目录", 0),
            (72, "启动命令", 0),
            (73, "端口（可选）", 0),
            (74, "备注", 0),
            (77, "登录 Windows 后自动进入托盘", 0),
            (78, "从旧版 config.json 添加项目，不会自动运行", 0),
            (79, "查看项目配置、日志和本地缓存", 0),
            (80, "", 0),
        ] {
            make(h, id, "STATIC", s, SS_LEFTNOWORDWRAP | SS_NOPREFIX, f)?;
        }
        for (id, s) in [
            (6, "搜索项目、进程或端口"),
            (12, "项目名称"),
            (13, "默认使用用户主目录"),
            (14, "命令由 cmd.exe 执行，仅运行可信内容"),
            (15, "1 – 65535"),
            (16, "可选"),
            (60, ""),
        ] {
            let c = input(h, id, s, id == 14 || id == 60)?;
            if id == 60 {
                unsafe {
                    SendMessageW(c, EM_SETREADONLY, 1, 0);
                }
            }
        }
        make(
            h,
            7,
            "LISTBOX",
            "",
            WS_TABSTOP
                | WS_VSCROLL
                | (LBS_HASSTRINGS | LBS_OWNERDRAWFIXED | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            0,
        )?;
        self.loaded = true;
        Ok(())
    }

    fn layout(&self) {
        if !self.loaded {
            return;
        }
        let h = self.h;
        let (width, height) = dimensions(h);
        if width < 400 || height < 300 {
            return;
        }
        let side = rail(width);
        let (x, end) = (side + 26, width - 26);
        let span = end - x;
        let mut show = vec![];
        let mut place = |id, a, b, c, d| {
            position(h, id, a, b, c, d);
            show.push(id);
        };
        unsafe {
            SetWindowLongPtrW(h, GWLP_USERDATA, self.page as isize + 1);
        }
        for id in 1..=3 {
            place(id, 12, 93 + (id - 1) * 54, side - 24, 46);
            active(h, id, id == self.tab());
        }
        place(90, 12, height - 122, side - 24, 46);
        place(55, 12, height - 68, side - 24, 46);
        let action_y = height - 76;
        match self.page {
            Page::Home | Page::Monitor => {
                let home = self.page == Page::Home;
                place(if home { 10 } else { 11 }, end - 128, 21, 128, 42);
                let chip = if span < 730 { 88 } else { 102 };
                let size = span - 3 * chip - 24;
                place(6, x + 36, 90, size - 46, 22);
                for i in 0..3 {
                    place(81 + i, end - (3 - i) * chip, 82, chip - 4, 38);
                }
                let list_height = height - 232;
                let rows = (list_height / 72).max(1);
                let step = list_height / rows;
                unsafe {
                    SendMessageW(child(h, 7), LB_SETITEMHEIGHT, 0, step as _);
                }
                place(7, x, 130, span, step * rows);
                let actions: &[i32] = if home {
                    &[20, 21, 22, 26, 23, 24, 25]
                } else {
                    &[30, 31, 32]
                };
                let count = actions.len() as i32;
                let width = ((span - 28) / count).min(if home { 86 } else { 127 });
                for (i, &id) in actions.iter().enumerate() {
                    place(
                        id,
                        end - 12 - (count - i as i32) * width,
                        action_y,
                        width - 4,
                        40,
                    );
                }
            }
            Page::Edit => {
                let f = x + 141;
                let room = end - 35 - f;
                place(12, f, 119, room - 200, 22);
                place(44, end - 165, 109, 130, 42);
                place(13, f, 182, room - 132, 22);
                place(42, end - 145, 172, 110, 42);
                place(14, f, 245, room - 132, height - 522);
                place(43, end - 145, 235, 110, 42);
                place(15, f, height - 233, 132, 22);
                place(16, f, height - 171, room, 22);
                place(41, end - 256, action_y, 114, 40);
                place(40, end - 138, action_y, 124, 40);
            }
            Page::Logs => {
                place(60, x + 20, 101, span - 40, height - 229);
                for (i, id) in (61..=63).enumerate() {
                    place(id, end - 428 + i as i32 * 138, action_y, 132, 40);
                }
            }
            Page::Settings => {
                for (i, id) in [51, 50, 52, 53].into_iter().enumerate() {
                    place(id, end - 156, 106 + i as i32 * 100, 136, 40);
                }
            }
        }
        if self.rows.is_empty() {
            show.retain(|id| *id != 7);
        }
        unsafe {
            for id in 1..=90 {
                let c = child(h, id);
                if !c.is_null() {
                    let visible = show.contains(&id);
                    if (GetWindowLongW(c, GWL_STYLE) as u32 & WS_VISIBLE != 0) != visible {
                        ShowWindow(c, if visible { SW_SHOWNA } else { SW_HIDE });
                    }
                }
            }
        }
        render(h)
    }
    fn tab(&self) -> i32 {
        match self.page {
            Page::Settings => 3,
            Page::Monitor => 2,
            _ => 1,
        }
    }
    fn goto(&mut self, page: Page) -> Result<()> {
        let h = self.h;
        self.page = page;
        self.filter = 0;
        self.selected = None;
        set(
            h,
            5,
            match page {
                Page::Home => "项目启动台",
                Page::Monitor => "服务监控",
                Page::Settings => "设置",
                Page::Logs => "项目日志",
                Page::Edit => {
                    if self.editing.is_some() {
                        "编辑项目"
                    } else {
                        "新建项目"
                    }
                }
            },
        );
        set(
            h,
            9,
            if page == Page::Edit {
                "仅运行可信的命令"
            } else {
                ""
            },
        );
        if page == Page::Settings {
            if self.installed {
                set(h, 51, if startup() { "已开启" } else { "已关闭" });
            } else {
                set(h, 77, "便携版不会注册登录自启");
                set(h, 51, "仅安装版");
                unsafe {
                    EnableWindow(child(h, 51), 0);
                }
            }
            self.sync_update_label();
        }
        if matches!(page, Page::Home | Page::Monitor) {
            set(h, 6, "");
        }
        self.layout();
        self.refresh()?;
        unsafe {
            SetFocus(child(
                h,
                match page {
                    Page::Edit => 12,
                    Page::Settings => 51,
                    Page::Logs => 60,
                    _ => 7,
                },
            ));
        }
        Ok(())
    }
    fn refresh(&mut self) -> Result<()> {
        if !matches!(self.page, Page::Home | Page::Monitor) {
            return Ok(());
        }
        let ports = ports::listeners()?;
        let monitor = self.page == Page::Monitor;
        let prev = self.selected.and_then(|i| self.ports.get(i)).cloned();
        self.ports = ports;
        if monitor {
            self.selected = prev.and_then(|l| self.ports.iter().position(|x| x == &l));
            let old = std::mem::take(&mut self.stats);
            let cores = std::thread::available_parallelism().map_or(1, usize::from) as f64;
            for l in &self.ports {
                if self.stats.contains_key(&l.pid) {
                    continue;
                }
                let Ok(s) = ports::sample(l.pid) else {
                    continue;
                };
                let now = Instant::now();
                let cpu = match old.get(&l.pid) {
                    Some((prev, t, _))
                        if prev.created == s.created
                            && now.duration_since(*t).as_millis() >= 300 =>
                    {
                        let v = s.cpu.saturating_sub(prev.cpu) as f64
                            / 100000.0
                            / now.duration_since(*t).as_secs_f64()
                            / cores;
                        format!("{v:.2}%")
                    }
                    Some((prev, _, v)) if prev.created == s.created => v.clone(),
                    _ => "—".into(),
                };
                self.stats.insert(l.pid, (s, now, cpu));
            }
        } else {
            self.stats.clear()
        }
        self.list();
        Ok(())
    }
    fn list(&mut self) {
        if !matches!(self.page, Page::Home | Page::Monitor) {
            return;
        }
        let h = self.h;
        let lb = child(h, 7);
        let key = value(h, 6).to_lowercase();
        let monitor = self.page == Page::Monitor;
        let mut lines = Vec::new();
        self.rows.clear();
        let mut totals = [0usize; 3];
        let mut push = |index: usize, name: String, desc: String, right: String, badge: &str| {
            let line = format!(
                "{}\t{}\t{right}\t{badge}",
                name.replace(['\t', '\n', '\r'], " "),
                desc.replace(['\t', '\n', '\r'], " ")
            );
            if line.to_lowercase().contains(&key) {
                let category = if monitor {
                    if self.ports[index].addr.is_ipv4() {
                        1
                    } else {
                        2
                    }
                } else if badge == "运行中" {
                    1
                } else {
                    2
                };
                totals[0] += 1;
                totals[category] += 1;
                if self.filter != 0 && self.filter != category {
                    return;
                }
                self.rows.push(index);
                if monitor {
                    lines.push(line);
                } else {
                    lines.push(format!("{line}\t{}", self.apps[index].id));
                }
            }
        };
        if monitor {
            for (i, l) in self.ports.iter().enumerate() {
                let (name, stats) = if let Some((s, _, cpu)) = self.stats.get(&l.pid) {
                    let name = Path::new(&s.path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    let mem = s
                        .memory
                        .map_or("—".into(), |m| format!("{} MiB", m / 1048576));
                    (name, format!("{cpu}|{mem}"))
                } else {
                    ("系统或受限进程".into(), String::new())
                };
                push(
                    i,
                    name,
                    format!(
                        "{}     PID {}|{stats}",
                        std::net::SocketAddr::new(l.addr, l.port),
                        l.pid
                    ),
                    format!("TCP  :{}", l.port),
                    "监听中",
                );
            }
        } else {
            for (i, p) in self.apps.iter().enumerate() {
                let running = self.jobs.get(&p.id);
                let status = if running.is_some() {
                    "运行中"
                } else if p
                    .port
                    .is_some_and(|port| self.ports.iter().any(|l| l.port == port))
                {
                    "端口占用"
                } else {
                    self.finished.get(&p.id).map_or("未启动", String::as_str)
                };
                let port = p.port.map_or(String::new(), |v| format!("  :{v}"));
                let desc = p
                    .notes
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .or(p.cwd.as_deref())
                    .unwrap_or("用户主目录");
                let kind = if p.task() { "任务" } else { "服务" };
                let elapsed = running.map_or(String::new(), |r| {
                    format!("    {} s", r.start.elapsed().as_secs())
                });
                push(
                    i,
                    p.name.clone(),
                    format!("{desc}{elapsed}"),
                    format!("{kind}{port}"),
                    status,
                );
            }
        }
        let filters = if monitor {
            ["全部", "IPv4", "IPv6"]
        } else {
            ["全部", "运行中", "未运行"]
        };
        for i in 0..3 {
            let id = 81 + i as i32;
            let text = format!("{}  {}", filters[i], totals[i]);
            if value(h, id) != text {
                set(h, id, &text);
            }
            active(h, id, self.filter == i);
        }
        let pos = self
            .rows
            .iter()
            .position(|i| Some(*i) == self.selected)
            .or_else(|| (!self.rows.is_empty()).then_some(0));
        self.selected = pos.map(|i| self.rows[i]);
        unsafe {
            if self.lines == lines
                && SendMessageW(lb, LB_GETCURSEL, 0, 0) == pos.map_or(-1, |i| i as isize)
            {
                self.buttons();
                return;
            }
            let old_top = SendMessageW(lb, LB_GETTOPINDEX, 0, 0);
            SendMessageW(lb, WM_SETREDRAW, 0, 0);
            SendMessageW(lb, LB_RESETCONTENT, 0, 0);
            for line in &lines {
                SendMessageW(lb, LB_ADDSTRING, 0, w(line).as_ptr() as _);
            }
            self.lines = lines;
            if let Some(i) = pos {
                SendMessageW(lb, LB_SETCURSEL, i, 0);
            }
            if old_top > 0 && (old_top as usize) < self.rows.len() {
                SendMessageW(lb, LB_SETTOPINDEX, old_top as _, 0);
            }
            SendMessageW(lb, WM_SETREDRAW, 1, 0);
            ShowWindow(
                lb,
                if self.rows.is_empty() {
                    SW_HIDE
                } else {
                    SW_SHOWNA
                },
            );
            render(lb);
        }
        self.buttons();
    }
    fn buttons(&self) {
        let h = self.h;
        let i = self.selected;
        let running =
            self.page == Page::Home && i.is_some_and(|v| self.jobs.contains_key(&self.apps[v].id));
        for id in [20, 21, 22, 23, 24, 25, 26, 30, 31, 32] {
            let enabled = i.is_some()
                && match id {
                    20 | 24 | 25 => !running,
                    21 | 22 => running,
                    _ => true,
                };
            unsafe {
                EnableWindow(child(h, id), enabled as _);
            }
        }
        let name = match i {
            Some(j) if self.page == Page::Home => self.apps[j].name.clone(),
            Some(j) => format!(
                "PID {}    ·    TCP {}",
                self.ports[j].pid, self.ports[j].port
            ),
            None if self.page == Page::Home && self.apps.is_empty() => {
                "新建项目，或在设置中导入旧版配置".into()
            }
            None => "未找到匹配项".into(),
        };
        if value(h, 9) != name {
            set(h, 9, &name);
            render(h)
        }
    }
    fn edit(&mut self, i: Option<usize>, p: Project) -> Result<()> {
        self.editing = i;
        self.task = p.task();
        for (id, s) in [
            (12, p.name),
            (13, p.cwd.unwrap_or_default()),
            (14, p.command),
            (15, p.port.map(|x| x.to_string()).unwrap_or_default()),
            (16, p.notes.unwrap_or_default()),
        ] {
            set(self.h, id, &s)
        }
        set(
            self.h,
            44,
            if self.task {
                "批处理任务"
            } else {
                "长期服务"
            },
        );
        self.goto(Page::Edit)
    }
    fn save(&mut self, apps: Vec<Project>) -> Result<()> {
        self.apps = store::save(&self.config, apps)?;
        self.goto(Page::Home)
    }
    fn import(&mut self) -> Result<()> {
        let Some(path) = browse(self.h, false, true) else {
            return Ok(());
        };
        let mut apps = self.apps.clone();
        let items = store::read(&path, true)?;
        for p in items {
            if !apps.iter().any(|a| {
                a.command == p.command && a.cwd == p.cwd && a.port == p.port && a.task() == p.task()
            }) {
                apps.push(p)
            }
        }
        let n = apps.len() - self.apps.len();
        if n == 0 {
            alert(self.h, "没有可新增的项目。")
        } else if confirm(
            self.h,
            &format!("追加 {n} 个项目？不会导入运行状态或执行命令。请先确认文件来源可信。"),
        ) {
            self.save(apps)?;
        }
        Ok(())
    }
    fn finish(&mut self, token: usize) -> Result<()> {
        let Some((id, run)) = self.jobs.iter().find(|(_, r)| r.token == token) else {
            return Ok(());
        };
        let Some(code) = run.result()? else {
            return Ok(());
        };
        let id = id.clone();
        let result = match code {
            0 => "已完成".to_string(),
            130 => "已停止".into(),
            n => format!("异常 {n}"),
        };
        if let Some(p) = self.apps.iter().find(|p| p.id == id) {
            if p.task() || code != 0 {
                tray(
                    self.h,
                    NIM_MODIFY,
                    &format!(
                        "{} · {result} · {} 秒",
                        p.name,
                        run.start.elapsed().as_secs()
                    ),
                );
            }
        }
        self.jobs.remove(&id);
        self.finished.insert(id, result);
        if unsafe { IsWindowVisible(self.h) } != 0 && self.page == Page::Home {
            self.list();
        }
        Ok(())
    }
    fn project(&mut self, action: usize, i: usize) -> Result<()> {
        let p = self.apps[i].clone();
        let h = self.h;
        let run = self.jobs.get(&p.id);
        match action {
            20..=22 => {
                if action != 20 {
                    let Some(r) = run else { return Ok(()) };
                    let token = r.token;
                    if !confirm(
                        h,
                        &format!(
                            "结束「{}」当前受管进程树{}？",
                            p.name,
                            if action == 22 { "并重新启动" } else { "" }
                        ),
                    ) {
                        return Ok(());
                    }
                    r.stop(token)?;
                    self.jobs.remove(&p.id);
                    self.finished.insert(p.id.clone(), "已停止".into());
                } else if run.is_some() {
                    return Ok(());
                }
                if action != 21 {
                    if action == 20
                        && !confirm(
                            h,
                            &format!(
                                "以当前用户运行「{}」？\n目录  {}\n\n{}",
                                p.name,
                                p.cwd.as_deref().unwrap_or("用户主目录"),
                                p.command
                            ),
                        )
                    {
                        return Ok(());
                    }
                    if self.notify.is_none() {
                        self.notify = Some(Notifications::new(h)?);
                    }
                    let job = Run::launch(&self.base, &p, self.notify.as_ref().unwrap())?;
                    self.jobs.insert(p.id, job);
                }
                self.refresh()?;
            }
            23 => {
                self.log = Some(i);
                self.goto(Page::Logs)?;
                set(h, 5, &format!("日志  /  {}", p.name));
                render(h);
                set(h, 60, "");
                self.logs()?;
            }
            24 if run.is_none() => self.edit(Some(i), p)?,
            25 if run.is_none()
                && confirm(h, &format!("从启动台删除「{}」？保留目录和日志。", p.name)) =>
            {
                let mut apps = self.apps.clone();
                apps.remove(i);
                self.save(apps)?;
            }
            26 => {
                let rows = ports::listeners()?;
                let l = rows
                    .iter()
                    .find(|l| {
                        Some(l.port) == p.port
                            && l.url().is_some()
                            && run.is_none_or(|r| r.owns(l.pid))
                    })
                    .or_else(|| {
                        rows.iter()
                            .find(|l| l.url().is_some() && run.is_some_and(|r| r.owns(l.pid)))
                    })
                    .ok_or("没有可用的本机回环地址")?;
                if run.is_none() && !confirm(h, "该端口由外部进程占用，仍要在浏览器中打开？")
                {
                    return Ok(());
                }
                shell(h, "open", &l.url().unwrap(), "")?;
            }
            _ => {}
        }
        Ok(())
    }
    fn logs(&self) -> Result<()> {
        let p = &self.apps[self.log.ok_or("未选择项目")?];
        let path = p.log(&self.base);
        if !path.try_exists()? {
            set(self.h, 9, "暂无日志。");
            return Ok(());
        }
        set(self.h, 60, &store::tail(&path)?);
        unsafe {
            let c = child(self.h, 60);
            SendMessageW(c, EM_SETSEL, usize::MAX, -1);
            SendMessageW(c, EM_LINESCROLL, 0, 200000);
        }
        set(
            self.h,
            9,
            "显示最近 64 KiB。可选中文字复制，完整输出见日志文件。",
        );
        Ok(())
    }
    fn show(&mut self) -> Result<()> {
        let first = !self.loaded;
        if first {
            self.init()?;
        }
        unsafe {
            ShowWindow(self.h, SW_RESTORE);
            if IsWindowVisible(self.h) == 0 {
                ShowWindow(self.h, SW_SHOW);
            }
            SetForegroundWindow(self.h);
            SetTimer(self.h, 1, 5000, None);
        }
        if first {
            self.goto(Page::Home)
        } else {
            self.refresh()
        }
    }
    fn sync_update_label(&self) {
        if !self.loaded {
            return;
        }
        let h = self.h;
        let label = match self.pending.as_ref() {
            Some(p) if p.downloading => "下载中…",
            Some(_) => "检查中…",
            None if self.available.is_some() => {
                if self.installed {
                    "下载更新"
                } else {
                    "查看新版"
                }
            }
            None => "检查更新",
        };
        set(h, 53, label);
        let channel = if self.installed {
            "安装版"
        } else {
            "便携版"
        };
        let status = if let Some(v) = &self.available {
            format!("发现 {}", v.tag)
        } else if self.installed {
            "每天自动检查".into()
        } else {
            "手动检查".into()
        };
        set(
            h,
            80,
            &format!("{channel}  {}   ·   {status}", env!("CARGO_PKG_VERSION")),
        );
        if self.page == Page::Settings {
            render(h)
        }
    }
    fn update(&mut self, manual: bool) -> Result<()> {
        if let Some(p) = &mut self.pending {
            if manual {
                p.manual = true;
            }
            return Ok(());
        }
        if !manual && (!self.installed || !update::due(&self.base)) {
            return Ok(());
        }
        let version = if manual { self.available.clone() } else { None };
        if let Some(v) = &version {
            if !self.installed {
                return shell(self.h, "open", &v.page(), "");
            }
            if !self.jobs.is_empty() || self.page == Page::Edit {
                return Err("请先保存编辑并停止受管项目，再下载更新。".into());
            }
            if !confirm(
                self.h,
                &format!(
                    "发现 {}。从 GitHub 下载安装包并校验 SHA-256？安装前会再次确认。",
                    v.tag
                ),
            ) {
                return Ok(());
            }
        }
        self.pending = Some(update::begin(
            self.h,
            self.base.clone(),
            self.installed,
            manual,
            version,
        )?);
        self.sync_update_label();
        Ok(())
    }
    fn finish_update(&mut self) -> Result<bool> {
        let Some(p) = &self.pending else {
            return Ok(false);
        };
        let result = match p.rx.try_recv() {
            Ok(v) => v,
            Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(false),
            Err(_) => Err("检查线程意外结束".to_owned()),
        };
        let manual = p.manual;
        self.pending = None;
        self.sync_update_label();
        match result {
            Ok(update::Outcome::Checked(v)) => {
                self.available = v;
                if self.installed && self.available.is_none() {
                    let _ = fs::create_dir_all(self.base.join("cache"));
                    let _ = fs::write(self.base.join("cache/last-check"), b"");
                }
                self.sync_update_label();
                if let Some(v) = &self.available {
                    if manual {
                        self.update(true)?;
                    } else {
                        tray(
                            self.h,
                            NIM_MODIFY,
                            &format!("发现 {}，请在设置中选择下载更新。", v.tag),
                        );
                    }
                } else if manual {
                    alert(
                        self.h,
                        &format!("当前已是最新正式版 {}。", env!("CARGO_PKG_VERSION")),
                    );
                }
            }
            Ok(update::Outcome::Ready(path, v)) => {
                if !self.jobs.is_empty() || self.page == Page::Edit {
                    alert(
                        self.h,
                        "已有运行项目或未保存编辑。已取消安装，请稍后重新更新。",
                    );
                } else if confirm(
                    self.h,
                    &format!(
                        "{} 校验通过。现在退出 Lite 并启动安装向导？项目和日志保留。",
                        v.tag
                    ),
                ) {
                    update::launch(&self.base, &path, &v)?;
                    return Ok(true);
                }
                let _ = fs::remove_file(path);
            }
            Err(e) if manual => {
                if confirm(
                    self.h,
                    &format!("无法完成更新检查或下载。\n{e}\n\n打开 GitHub 发行页手动查看？"),
                ) {
                    shell(
                        self.h,
                        "open",
                        "https://github.com/BigWai1312/local-ops-windows/releases",
                        "",
                    )?;
                }
            }
            _ => {}
        }
        Ok(false)
    }
    fn action(&mut self, id: usize) -> Result<bool> {
        let h = self.h;
        let i = self.selected;
        match id {
            1..=3=>{
                if self.page!=Page::Edit||confirm(h,"放弃尚未保存的编辑？"){
                    self.goto([Page::Home,Page::Monitor,Page::Settings][id-1])?;
                }
            }
            6=>self.list(),
            81..=83 if matches!(self.page,Page::Home|Page::Monitor)=>{self.filter=id-81;self.selected=None;self.list();}
            7 if matches!(self.page,Page::Home|Page::Monitor)=>{
                let n=unsafe{SendMessageW(child(h,7),LB_GETCURSEL,0,0)};
                self.selected=self.rows.get(n as usize).copied();
                self.buttons();
            }
            10=>self.edit(None,Project::default())?,
            11=>self.refresh()?,
            20..=26 if self.page==Page::Home=>if let Some(i)=i{self.project(id,i)?},
            30..=32 if self.page==Page::Monitor=>{
                let l=self.ports.get(i.ok_or("请选择端口")?).ok_or("端口已变化")?;
                let s=self.stats.get(&l.pid).map(|v|&v.0);
                match id {
                    30=>shell(h,"open",&l.url().ok_or("只允许打开本机回环地址")?,"")?,
                    31=>{
                        let name=s.and_then(|s|Path::new(&s.path).file_stem()).map(|s|s.to_string_lossy().into_owned()).unwrap_or_default();
                        self.edit(None,Project{name,port:Some(l.port),..Default::default()})?;
                    }
                    _=>{
                        if self.jobs.values().any(|r|r.owns(l.pid)){return Err("这是受管项目，请在启动台停止。".into())}
                        ports::force(h,l.port,l.pid,s.ok_or("无法核验进程身份")?.created,false)?;
                        self.refresh()?;
                    }
                }
            }
            40 if self.page==Page::Edit=>{
                let dir=value(h,13);
                let port=value(h,15);
                let p=Project{id:match self.editing{Some(i)=>self.apps[i].id.clone(),None=>format!("{:016x}",store::random()?)},
                    name:value(h,12).trim().into(),command:value(h,14),cwd:(!dir.trim().is_empty()).then(||dir.trim().into()),
                    port:if port.trim().is_empty(){None}else{Some(port.trim().parse().map_err(|_|"端口应为 1–65535")?)},
                    notes:Some(value(h,16)),kind:Some(if self.task{"task"}else{"service"}.into())};
                p.validate()?;
                let mut apps=self.apps.clone();
                if let Some(i)=self.editing{apps[i]=p}else{apps.push(p)}
                self.save(apps)?;
            }
            41|61=>self.goto(Page::Home)?,
            42=>if let Some(path)=browse(h,true,false){set(h,13,&path.to_string_lossy())},
            43=>if let Some(path)=browse(h,false,false){
                let prefix=match path.extension().and_then(|s|s.to_str()).unwrap_or_default().to_lowercase().as_str(){
                    "py"=>"python ","ps1"=>"powershell.exe -NoProfile -File ","js"=>"node ","cmd"|"bat"=>"call ",_=>""
                };
                set(h,13,&path.parent().unwrap().to_string_lossy());set(h,14,&format!("{prefix}\"{}\"",path.display()));
                if value(h,12).is_empty(){set(h,12,&path.file_stem().unwrap().to_string_lossy())}
            }
            44=>{self.task=!self.task;set(h,44,if self.task{"批处理任务"}else{"长期服务"});}
            50=>self.import()?,
            51 if self.installed=>{toggle()?;self.goto(Page::Settings)?;}
            52=>shell(h,"open",&self.base.to_string_lossy(),"")?,
            53=>{self.show()?;self.update(true)?;return self.finish_update()}
            94=>{let _=self.update(false);}
            62=>self.logs()?,
            63=>{let path=self.apps[self.log.ok_or("请选择项目")?].log(&self.base);if path.is_file(){shell(h,"open",&path.to_string_lossy(),"")?}else{return Err("暂无日志".into())}}
            90 if self.tray=>unsafe{KillTimer(h,1);ShowWindow(h,SW_HIDE);self.stats.clear();self.ports.clear();if self.page==Page::Monitor{self.selected=None;}}
            55|90=>{
                if self.jobs.is_empty()||confirm(h,&format!("退出 Lite 会结束它启动的 {} 个项目及其子进程，确定退出？\n如需保持运行，请取消并关闭窗口到托盘。",self.jobs.len())){
                    for run in self.jobs.values(){run.stop(run.token)?;}
                    return Ok(true)
                }
            }
            91=>self.layout(),
            92 if unsafe{IsWindowVisible(h)!=0 && IsIconic(h)==0}=>{
                if self.pending.is_some() && self.finish_update()?{return Ok(true)}
                for token in self.jobs.values().map(|r|r.token).collect::<Vec<_>>(){self.finish(token)?}
                self.refresh()?;
            }
            93=>self.show()?,
            95=>popup(h),
            _=>{}
        }
        Ok(false)
    }
}
pub fn run(base: PathBuf, background: bool) -> Result<()> {
    unsafe {
        let mutex = CreateMutexW(null(), 0, w("Local\\LocalOpsLite.0.1").as_ptr());
        let existing = GetLastError() == ERROR_ALREADY_EXISTS;
        let _lock = jobs::owned(mutex)?;
        if existing {
            if !background {
                for _ in 0..25 {
                    let h = FindWindowW(w(CLASS).as_ptr(), null());
                    if !h.is_null() {
                        PostMessageW(h, REOPEN, 0, 0);
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(40))
                }
            }
            return Ok(());
        }
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let h = window()?;
        let mut app = App::new(h, base)?;
        app.tray = tray(h, NIM_ADD, "");
        if !background || !app.tray {
            app.show()?
        }
        if app.installed {
            SetTimer(h, 2, update::DAY, None);
            let _ = app.update(false);
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            let result = match m.message {
                EVENT => app.action(m.wParam),
                update::FINISHED => app.finish_update(),
                DONE => app.finish(m.wParam).map(|_| false),
                REOPEN => app.action(93),
                REICON => {
                    app.tray = tray(h, NIM_ADD, "");
                    if !app.tray {
                        app.show()?
                    }
                    Ok(false)
                }
                ICON => {
                    DispatchMessageW(&m);
                    continue;
                }
                WM_KEYDOWN if m.wParam == VK_F5 as usize => {
                    app.action(if app.page == Page::Logs { 62 } else { 11 })
                }
                WM_KEYDOWN if m.wParam == VK_ESCAPE as usize => {
                    app.action(if matches!(app.page, Page::Edit | Page::Logs) {
                        1
                    } else {
                        90
                    })
                }
                _ => {
                    if IsDialogMessageW(h, &m) == 0 {
                        TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                    continue;
                }
            };
            match result {
                Ok(true) => break,
                Err(e) if m.message == EVENT && m.wParam == 92 => set(h, 9, &e.to_string()),
                Err(e) => alert(h, &e.to_string()),
                _ => {}
            }
        }
        KillTimer(h, 2);
        tray(h, NIM_DELETE, "");
        DestroyWindow(h);
        CoUninitialize();
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn hidden_window() -> Result<()> {
    use windows_sys::Win32::Graphics::Gdi::*;
    unsafe {
        let h = window()?;
        let mut app = App::new(h, std::env::current_dir()?.join("../tmp/test-lite-view"))?;
        let mut m = MSG::default();
        while PeekMessageW(&mut m, h, EVENT, EVENT, PM_REMOVE) != 0 {}
        for (input, action) in [
            (WM_LBUTTONUP, 93),
            (WM_LBUTTONDBLCLK, 93),
            (WM_RBUTTONUP, 95),
            (WM_CONTEXTMENU, 95),
        ] {
            SendMessageW(h, ICON, 1, input as _);
            assert_ne!(PeekMessageW(&mut m, h, EVENT, EVENT, PM_REMOVE), 0);
            assert_eq!(m.wParam, action);
            PostMessageW(h, ICON, 1, input as _);
            assert_ne!(PeekMessageW(&mut m, h, ICON, ICON, PM_REMOVE), 0);
            DispatchMessageW(&m);
            assert_ne!(PeekMessageW(&mut m, h, EVENT, EVENT, PM_REMOVE), 0);
            assert_eq!(m.wParam, action);
        }
        if std::env::var_os("LITE_SMALL").is_some() {
            SetWindowPos(h, null_mut(), 0, 0, 840, 640, SWP_NOMOVE | SWP_NOACTIVATE);
        }
        app.init()?;
        app.apps = [
            "前端预览",
            "文档服务",
            "数据备份",
            "API Gateway",
            "本地缓存服务",
            "清单同步",
            "图片工作台",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, name)| Project {
            name: name.into(),
            port: Some(3200 + i as u16),
            notes: Some(
                [
                    "前端开发与热更新",
                    "本地文档与全文检索",
                    "每日导出开发数据",
                    "开发环境接口代理",
                    "共享测试缓存",
                    "同步工作区文件",
                    "本地素材预览",
                ][i]
                    .into(),
            ),
            command: "echo hello".into(),
            kind: Some(if i == 2 { "task" } else { "service" }.into()),
            ..Default::default()
        })
        .collect();
        app.goto(Page::Home)?;
        assert_eq!(app.rows.len(), 7);
        app.action(82)?;
        assert!(app.rows.is_empty());
        app.action(83)?;
        assert_eq!(app.rows.len(), 7);
        app.action(81)?;
        set(h, 6, "备份");
        app.list();
        assert_eq!(app.selected, Some(2));
        set(h, 6, "");
        app.list();
        for (id, page) in [
            ("home", Page::Home),
            ("edit", Page::Edit),
            ("settings", Page::Settings),
            ("monitor", Page::Monitor),
        ] {
            if page == Page::Edit {
                app.edit(Some(1), app.apps[1].clone())?;
                assert_eq!(value(h, 12), "文档服务");
            } else {
                app.goto(page)?;
            }
            if std::env::var_os("LITE_RENDER_TEST").is_some() {
                if matches!(page, Page::Home | Page::Monitor) {
                    let lb = child(h, 7);
                    SendMessageW(lb, LB_RESETCONTENT, 0, 0);
                    for (i, p) in app.apps.iter().enumerate() {
                        let line = if page == Page::Monitor {
                            format!(
                                "{}\t127.0.0.1:{}     PID {}|0.02%|21 MiB\tTCP  :{}\t监听中",
                                [
                                    "node.exe",
                                    "python.exe",
                                    "dotnet.exe",
                                    "api.exe",
                                    "cache.exe",
                                    "sync.exe",
                                    "web.exe"
                                ][i],
                                3200 + i,
                                1200 + i,
                                3200 + i
                            )
                        } else {
                            format!(
                                "{}\t{}\t{}\t{}",
                                p.name,
                                p.notes.as_deref().unwrap(),
                                if p.task() {
                                    "任务".into()
                                } else {
                                    format!("服务  :{}", 3200 + i)
                                },
                                [
                                    "运行中",
                                    "运行中",
                                    "已完成",
                                    "未启动",
                                    "端口占用",
                                    "未启动",
                                    "未启动"
                                ][i]
                            )
                        };
                        SendMessageW(lb, LB_ADDSTRING, 0, w(&line).as_ptr() as _);
                    }
                    SendMessageW(lb, LB_SETCURSEL, 3, 0);
                    set(
                        h,
                        9,
                        if page == Page::Home {
                            "API Gateway"
                        } else {
                            "PID 1203    ·    TCP 3203"
                        },
                    );
                    for (i, s) in (if page == Page::Monitor {
                        ["全部  7", "IPv4  7", "IPv6  0"]
                    } else {
                        ["全部  7", "运行中  2", "未运行  5"]
                    })
                    .iter()
                    .enumerate()
                    {
                        set(h, 81 + i as i32, s)
                    }
                }
                let (width, height) = dimensions(h);
                let src = GetDC(h);
                let dc = CreateCompatibleDC(src);
                let mut bi = BITMAPINFO::default();
                bi.bmiHeader = BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as _,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                };
                let mut bits = null_mut();
                let bm = CreateDIBSection(src, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                assert!(!bm.is_null() && !bits.is_null());
                let previous = SelectObject(dc, bm);
                SendMessageW(h, WM_ERASEBKGND, dc as _, 0);
                let mut bounds = RECT::default();
                let mut origin = POINT::default();
                GetWindowRect(h, &mut bounds);
                ClientToScreen(h, &mut origin);
                SetViewportOrgEx(
                    dc,
                    bounds.left - origin.x,
                    bounds.top - origin.y,
                    null_mut(),
                );
                SendMessageW(h, WM_PRINT, dc as _, (PRF_CLIENT | PRF_CHILDREN) as _);
                GdiFlush();
                let bytes =
                    std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize);
                fs::write(format!("../tmp/lite-{id}-{width}-{height}.bgra"), bytes)?;
                SelectObject(dc, previous);
                DeleteObject(bm);
                DeleteDC(dc);
                ReleaseDC(h, src);
            }
        }
        app.goto(Page::Monitor)?;
        assert_eq!(app.ports.len(), app.rows.len());
        assert_eq!(IsWindowVisible(h), 0);
        DestroyWindow(h);
    }
    Ok(())
}

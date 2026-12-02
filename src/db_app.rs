//! The database-only app: one `.sqlite` 多维表格 at a time, the file's tables as
//! tabs over the grid — after 飞书's Bitable. No notes, boards or library: the
//! window opens on a database and stays a database.

use crate::settings::tr;
use crate::table::{BaseState, TableRef, TableView};
use crate::theme::Theme;
use crate::ui::{window_controls, TitleBarExt};
use gpui::*;
use std::path::{Path, PathBuf};

pub struct DbApp {
    path: Option<PathBuf>,
    state: Option<Entity<BaseState>>,
    view: Option<Entity<TableView>>,
    /// 新建数据库 failed: shown under the header.
    error: Option<SharedString>,
}

impl DbApp {
    pub fn new(path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut app = DbApp { path: None, state: None, view: None, error: None };
        if let Some(p) = path.or_else(last_open) { app.open(p, window, cx); }
        app
    }

    /// Show the database at `path` (the same one again: nothing to do).
    fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        crate::logging::write(&format!("db open {:?}", path));
        if self.path.as_deref() == Some(path.as_path()) { return; }
        let state = BaseState::open(&path, cx);
        let shown = TableRef::new(path.display().to_string());
        let view = cx.new(|cx| TableView::new(state.clone(), &shown, true, true, window, cx));
        self.state = Some(state);
        self.view = Some(view);
        self.path = Some(path.clone());
        self.error = None;
        remember(&path);
        cx.notify();
    }

    /// 新建数据库…: ask where it goes, write a blank base there and open it.
    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)).or_else(dirs::document_dir).or_else(dirs::home_dir).unwrap_or_default();
        let prompt = cx.prompt_for_new_path(&dir, Some("未命名数据库.sqlite"));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = prompt.await else { return };
            let path = if path.extension().is_none() { path.with_extension("sqlite") } else { path };
            let made = if path.exists() { Ok(()) } else { fdl_core::table::sqlite::create(&path, &crate::table::blank_base()) };
            let _ = this.update_in(cx, move |app, window, cx| match made {
                Ok(()) => app.open(path, window, cx),
                Err(e) => {
                    crate::logging::write(&format!("database create failed {:?}: {e:#}", path));
                    app.error = Some(format!("{}：{e:#}", tr("无法新建数据库", "Could not create the database")).into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// 打开数据库…: the system open panel, `.sqlite` files.
    fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("打开数据库", "Open Database").into()),
            extensions: Some(vec!["sqlite".into()]),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update_in(cx, |app, window, cx| app.open(path, window, cx));
        })
        .detach();
    }
}

impl Render for DbApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::design::menu::set_viewport(window);
        let (title, detail) = match &self.path {
            Some(p) => (
                p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| tr("数据库", "Database").to_string()),
                p.display().to_string(),
            ),
            None => (tr("数据库", "Database").to_string(), String::new()),
        };
        let header = div()
            .id("db-only-head")
            .flex_none()
            .h(px(crate::app::HEADER_H))
            .flex()
            .items_center()
            .gap(px(12.))
            .pl(px(16.))
            .pr(px(crate::ui::WINDOW_CONTROLS_W))
            .border_b_1()
            .border_color(Theme::line_divider())
            .bg(Theme::bg_body())
            // the header drags the window and double-clicks to maximize, as the source app's does
            .title_bar()
            .child(crate::design::icon("doc-table", 18., Theme::primary()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(Theme::text()).child(title))
                    .child(div().text_size(px(11.)).text_color(Theme::text_caption()).overflow_hidden().whitespace_nowrap().text_ellipsis().child(detail)),
            )
            .child(
                crate::design::Button::outline("db-new")
                    .icon("plus")
                    .label(tr("新建数据库", "New Database"))
                    .no_drag()
                    .on_click(cx.listener(|app, _, window, cx| app.create(window, cx))),
            )
            .child(
                crate::design::Button::outline("db-open")
                    .icon("folder")
                    .label(tr("打开数据库", "Open Database"))
                    .no_drag()
                    .on_click(cx.listener(|app, _, window, cx| app.pick(window, cx))),
            );
        let error = self.error.clone().map(|e| {
            div().id("db-error").flex_none().px(px(16.)).py(px(8.)).bg(Theme::danger_cell()).text_size(px(12.)).text_color(Theme::danger()).child(e)
        });
        let body = match &self.view {
            Some(view) => div().flex_1().min_h_0().child(view.clone()).into_any_element(),
            None => empty(cx).into_any_element(),
        };
        div().id("db-only").relative().size_full().flex().flex_col().bg(Theme::bg_body()).text_color(Theme::text()).child(header).children(error).child(body)
            .children(window_controls(window))
    }
}

/// Nothing open yet: a quiet page with the two ways in.
fn empty(cx: &mut Context<DbApp>) -> Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .child(crate::design::icon("doc-table", 40., Theme::text_placeholder()))
                .child(div().text_size(px(16.)).font_weight(FontWeight::MEDIUM).child(tr("新建或打开一个数据库", "New or open a database")))
                .child(div().text_size(px(12.)).text_color(Theme::text_caption()).child(tr(".sqlite 多维表格文件", "A .sqlite Bitable file")))
                .child(
                    div().flex().gap(px(8.))
                        .child(
                            crate::design::Button::primary("db-new-empty")
                                .icon("plus")
                                .label(tr("新建数据库", "New Database"))
                                .on_click(cx.listener(|app, _, window, cx| app.create(window, cx))),
                        )
                        .child(
                            crate::design::Button::outline("db-open-empty")
                                .icon("folder")
                                .label(tr("打开数据库", "Open Database"))
                                .on_click(cx.listener(|app, _, window, cx| app.pick(window, cx))),
                        ),
                ),
        )
}

/// The database opened last, kept beside the app's own data.
fn recent_file() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("Quiet").join("database-last.txt"))
}

fn last_open() -> Option<PathBuf> {
    let text = std::fs::read_to_string(recent_file()?).ok()?;
    let path = PathBuf::from(text.trim());
    path.exists().then_some(path)
}

fn remember(path: &Path) {
    let Some(file) = recent_file() else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, path.to_string_lossy().as_bytes());
}

/// The database-only window. `initial`: the file given on the command line, if any.
pub fn run(initial: Option<PathBuf>, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(820.)), cx))),
        window_min_size: Some(size(px(760.), px(520.))),
        window_background: crate::theme::window_background(),
        app_id: Some(crate::APP_ID.into()),
        // the app draws the caption itself (`ui::window_controls`): the header drags the window,
        // and 最小化 / 最大化 / 关闭 keep Windows' own hit-test areas
        titlebar: Some(TitlebarOptions { title: Some("Quiet 数据库".into()), appears_transparent: cfg!(any(target_os = "macos", target_os = "windows")), ..Default::default() }),
        app_owns_titlebar_drag: true,
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| cx.new(|cx| DbApp::new(initial.clone(), window, cx)))
        .expect("open window");
}

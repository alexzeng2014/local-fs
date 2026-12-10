//! The chrome around the view: the bar (the views, the tools), 表内搜索, the bar for ticked rows, and every menu
//! that is a plain list (field, cell, view, table, 统计, more). Forms and
//! panels are `fields` and `panels`; cell editors are `editors`.

use super::style::*;
use super::*;
use crate::ui::{ui_text, TipExt};

fn label(s: &str) -> String { crate::settings::label(s) }

/// The tools of a view as icons (a set one blue with its count), each with its tip:
/// 添加记录 when `add`, then 字段配置, 筛选, 分组, 排序, 行高 and 填色.
fn tool_icons(v: &TableView, t: &Table, view: &View, add: bool, cx: &Context<TableView>) -> Div {
    let o = &view.opts;
    let hidden = o.hidden.iter().filter(|f| t.field(**f).is_some()).count();
    let mut tools: Vec<(&'static str, &'static str, &'static str, usize, panels::Kind)> = vec![
        ("tb-t-fields", "view-settings", "字段配置", hidden, panels::Kind::Fields), ("tb-t-filter", "text-search", "筛选", o.filter.conds.len(), panels::Kind::Filter),
        ("tb-t-group", "view-list", "分组", o.groups.len(), panels::Kind::Group), ("tb-t-sort", "sort-down", "排序", o.sorts.len(), panels::Kind::Sort)];
    tools.push(("tb-t-height", "list", "行高", 0, panels::Kind::RowHeight));
    tools.push(("tb-t-color", "palette", "填色", o.colors.len(), panels::Kind::Color));
    // the pane's bar (`add`) has room to name its main tools; a page's one line keeps to icons
    let named = |id: &str| add && matches!(id, "tb-t-fields" | "tb-t-filter" | "tb-t-group" | "tb-t-sort" | "tb-t-height" | "tb-t-color");
    let mut row = div().flex_none().flex().items_center().gap(px(4.));
    for (id, glyph, tip, n, kind) in tools {
        let b = if named(id) {
            let name = crate::settings::label(tip);
            crate::design::Button::ghost(id).icon(glyph).has_popup().selected(n > 0).label(if n > 0 { format!("{name} {n}") } else { name.to_string() })
        } else { tool_btn(id, glyph, n).tip_above(crate::settings::text(tip), None) };
        // hung from the button (at the bar's right: its right edges lined up), its height kept to the window
        row = row.child(b.relative().child(v.anchor(id))
            .on_click(cx.listener(move |v, _, window, cx| v.hang_popup(id, crate::design::Align::End, |v, pos| panels::open(v, kind, pos, window, cx)))));
    }
    row
}

/// A square tool of the bar (`design::Button`, ghost, 28); `off` greys it out and makes it inert.
fn icon_button(id: &'static str, glyph: &'static str, off: bool) -> crate::design::Button { crate::design::Button::ghost(id).icon(glyph).disabled(off) }

/// The pane's chrome: left, the table's views as tabs (飞书's 视图 bar) and 添加记录; right, 撤销 and
/// 重做, the view's tools (字段配置 … 填色), 表内搜索, the 「…」 menu (and, for a page's table opened
/// full, back to the page).
pub(crate) fn bar(v: &TableView, base: &Base, t: &Table, view: &View, cx: &Context<TableView>) -> AnyElement {
    let _ = base;
    let (can_undo, can_redo) = { let d = &v.state.read(cx).doc; (d.can_undo(), d.can_redo()) };
    let divider = || div().flex_none().w(px(1.)).h(px(16.)).mx(px(4.)).bg(line());
    let mut views = div().flex_none().flex().items_center().gap(px(2.)).overflow_hidden();
    for vw in &t.views { views = views.child(view_tab(v, view, vw, cx)); }
    views = views.child(icon_button("tb-view-add", "plus", false).tip_above(crate::settings::text("新建视图"), None)
        .on_mouse_down(MouseButton::Left, cx.listener(|v, ev: &MouseDownEvent, _, cx| { cx.stop_propagation(); open_new_view_menu(v, ev.position, cx) })));
    let left = div().flex_none().flex().items_center().gap(px(4.)).min_w_0()
        .child(views)
        .child(divider())
        .child(crate::design::Button::ghost("tb-add").icon("plus").label(crate::settings::label("添加记录")).on_click(cx.listener(|v, _, window, cx| v.add_record(None, window, cx))));
    let right = div().flex_none().flex().items_center().gap(px(4.))
        .child(icon_button("tb-undo", "undo", !can_undo).on_click(cx.listener(|v, _, _, cx| v.undo(cx))))
        .child(icon_button("tb-redo", "redo", !can_redo).on_click(cx.listener(|v, _, _, cx| v.redo(cx))))
        .child(divider())
        .child(tool_icons(v, t, view, true, cx))
        .child(divider())
        .child(icon_button("tb-find", "search", false).on_click(cx.listener(|v, _, window, cx| v.open_find(window, cx))))
        .child(icon_button("tb-more", "ellipsis", false).has_popup().relative().child(v.anchor("tb-more")).on_click(cx.listener(|v, _, _, cx| v.hang_popup("tb-more", crate::design::Align::End, |v, pos| v.open_popup(pos, Popup::More, cx)))))
        .when(!v.standalone, |d| d.child(icon_button("tb-collapse", "x", false).tip_above(crate::settings::text("退出全屏"), None).on_click(cx.listener(|_, _, _, cx| cx.emit(TableEvent::Close)))));
    div().id("tb-bar").flex_none().h(px(BAR_H)).flex().items_center().justify_between().gap(px(8.)).px(px(12.)).border_b_1().border_color(line())
        .child(left).child(right)
        .into_any_element()
}

/// One view of the table shown, as a tab: its kind's mark and name; the one shown lit.
fn view_tab(v: &TableView, view: &View, vw: &View, cx: &Context<TableView>) -> AnyElement {
    let (vid, on) = (vw.id, vw.id == view.id);
    let renaming = matches!(v.rename, Some(Rename::View(x)) if x == vid);
    let glyph = match vw.kind { ViewKind::Grid => "view-grid", ViewKind::Calendar => "ft-date", ViewKind::Dashboard => "sigma", _ => "view-list" };
    div().id(("tb-view", vid)).flex_none().h(px(28.)).pl(px(10.)).pr(px(if on && !renaming { 4. } else { 10. })).flex().items_center().gap(px(6.)).rounded(px(6.)).cursor_pointer()
        .when(on, |d| d.bg(Theme::fill_hover()))
        .when(!on, |d| d.hover(|s| s.bg(Theme::fill_hover())))
        .child(icon(glyph, 14., if on { Theme::primary() } else { Theme::icon() }))
        .child(if renaming {
            rename_frame(div().flex_none().w(px(120.)).h(px(22.)).px(px(6.)), cx).child(div().flex_1().child(v.aux.clone())).into_any_element()
        } else {
            div().max_w(px(160.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(if on { Theme::text() } else { Theme::text_caption() }).when(on, |d| d.font_weight(FontWeight::MEDIUM)).child(ui_text(vw.name.clone())).into_any_element()
        })
        // the view shown has its menu: rename, add, copy or delete a view
        .when(on && !renaming, |d| d.child(div().id("tb-view-more").flex_none().size(px(18.)).rounded(px(4.)).flex().items_center().justify_center().hover(|s| s.bg(Theme::fill_hover_strong()))
            .child(icon("chevron-down", 12., Theme::text_caption()))
            .on_mouse_down(MouseButton::Left, cx.listener(move |v, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                // the menu hangs from the chevron, its right edge on it: under the tab, out of the toolbar
                v.open_popup(point(ev.position.x, ev.position.y + px(8.)), Popup::ViewMenu(vid), cx);
                v.popup_corner = Some(Anchor::TopRight);
            }))))
        .on_click(cx.listener(move |v, ev: &ClickEvent, window, cx| {
            if v.rename.is_some() { return; }
            if ev.click_count() >= 2 { v.begin_rename(Rename::View(vid), window, cx); } else { v.show_view(vid, window, cx); }
        }))
        .on_mouse_down(MouseButton::Right, cx.listener(move |v, ev: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            v.open_popup(point(ev.position.x, ev.position.y), Popup::ViewMenu(vid), cx);
            v.popup_corner = Some(Anchor::TopRight);
        }))
        .into_any_element()
}

/// The kinds a new view can be: 表格, 看板, 日历 and 仪表盘.
const NEW_VIEWS: [ViewKind; 4] = [ViewKind::Grid, ViewKind::Kanban, ViewKind::Calendar, ViewKind::Dashboard];

fn new_view_label(kind: ViewKind) -> SharedString {
    let s = match kind { ViewKind::Grid => label("表格视图"), ViewKind::Kanban => label("看板视图"), ViewKind::Calendar => label("日历视图"), ViewKind::Dashboard => label("仪表盘"), _ => label("视图") };
    SharedString::from(s)
}

fn new_view_glyph(kind: ViewKind) -> &'static str {
    match kind { ViewKind::Grid => "view-grid", ViewKind::Calendar => "ft-date", ViewKind::Dashboard => "sigma", _ => "view-list" }
}

/// The kind's first fields, so a new view has something to show at once.
fn default_view_opts(t: &Table, kind: ViewKind, opts: &mut ViewOpts) {
    let stack = t.fields.iter().find(|f| matches!(f.ty, FieldType::SingleSelect | FieldType::MultiSelect | FieldType::Person)).map(|f| f.id);
    let date = t.fields.iter().find(|f| f.ty.is_date() && !f.ty.computed()).or_else(|| t.fields.iter().find(|f| f.ty.is_date())).map(|f| f.id);
    let nums = |ty: FieldType| matches!(ty, FieldType::Number | FieldType::Currency | FieldType::Progress | FieldType::Rating | FieldType::AutoNumber | FieldType::Formula);
    match kind {
        ViewKind::Kanban => opts.stack = stack,
        ViewKind::Calendar => opts.date = date,
        ViewKind::Dashboard => {
            opts.measure = t.fields.iter().find(|f| nums(f.ty)).map(|f| f.id);
            opts.dimension = stack.or_else(|| t.fields.iter().find(|f| f.ty.is_date()).map(|f| f.id));
        }
        _ => {}
    }
}

/// 新建视图: the four kinds, made with a field of their own to show.
fn open_new_view_menu(v: &mut TableView, at: Point<Pixels>, cx: &mut Context<TableView>) {
    let items = NEW_VIEWS.iter().map(|k| DropItem::new(new_view_label(*k)).glyph(new_view_glyph(*k))).collect();
    let tid = v.table;
    v.open_dropdown(Bounds::new(at, size(px(1.), px(1.))), 190., items, move |v, i, window, cx| {
        let kind = NEW_VIEWS[i];
        let Some(id) = v.edit(cx, |d| d.add_view(tid, kind, "")) else { return };
        let defaults = { let st = v.state.read(cx); st.doc.base.table(tid).map(|t| { let mut o = ViewOpts::default(); default_view_opts(t, kind, &mut o); o }).unwrap_or_default() };
        v.show_view(id, window, cx);
        // the fields it draws from, written after the view is the shown one so the save keeps them
        v.edit(cx, |d| d.edit_view(tid, id, |vw| {
            if kind == ViewKind::Kanban { vw.opts.stack = defaults.stack.or(vw.opts.stack); }
            if kind == ViewKind::Calendar { vw.opts.date = defaults.date.or(vw.opts.date); }
            if kind == ViewKind::Dashboard { vw.opts.measure = defaults.measure; vw.opts.dimension = defaults.dimension; }
        }));
        cx.notify();
    }, cx);
}

/// A view tab's menu.
fn view_menu(v: &TableView, t: &Table, vid: ViewId, cx: &Context<TableView>) -> AnyElement {
    if t.view(vid).is_none() { return div().into_any_element() }
    let tid = t.id;
    let only = t.views.len() <= 1;
    let kind = t.view(vid).map(|x| x.kind).unwrap_or(ViewKind::Grid);
    let mut menu = shell("tb-view-menu", crate::design::menu_w::SM, v.popup_room(), cx)
        .child(menu_item("tb-vm-rename", "pen-line", label("重命名视图"), false).on_click(cx.listener(move |v, _, window, cx| { v.popup = None; v.begin_rename(Rename::View(vid), window, cx); })));
    // a 看板 / 日历 / 仪表盘 picks the fields it draws from here
    let cur = t.view(vid).map(|x| x.opts.clone()).unwrap_or_default();
    let field_row = |index: usize, name: &str, on: bool, f: FieldId, what: u8, vid: ViewId| {
        crate::design::MenuItem::new(SharedString::from(format!("tb-vm-field-{what}-{index}"))).label(name.to_string()).checked(on)
            .on_click(cx.listener(move |v, _, _, cx| {
                v.popup = None;
                v.edit(cx, |d| d.edit_view(tid, vid, |vw| match what {
                    0 => vw.opts.stack = Some(f),
                    1 => vw.opts.date = Some(f),
                    2 => vw.opts.measure = Some(f),
                    3 => vw.opts.dimension = Some(f),
                    4 => vw.opts.measure = None,
                    _ => vw.opts.dimension = None,
                }));
                cx.notify();
            }))
    };
    match kind {
        ViewKind::Kanban => {
            menu = menu.child(crate::design::MenuLabel::new(label("分组字段")));
            for (i, f) in t.fields.iter().filter(|f| matches!(f.ty, FieldType::SingleSelect | FieldType::MultiSelect | FieldType::Person)).take(12).enumerate() {
                menu = menu.child(field_row(i, &f.name, cur.stack == Some(f.id), f.id, 0, vid));
            }
        }
        ViewKind::Calendar => {
            menu = menu.child(crate::design::MenuLabel::new(label("日期字段")));
            for (i, f) in t.fields.iter().filter(|f| f.ty.is_date()).take(12).enumerate() {
                menu = menu.child(field_row(i, &f.name, cur.date == Some(f.id), f.id, 1, vid));
            }
        }
        ViewKind::Dashboard => {
            menu = menu.child(crate::design::MenuLabel::new(label("数值字段")));
            menu = menu.child(field_row(0, &label("只用记录数"), cur.measure.is_none(), 0, 4, vid));
            for (i, f) in t.fields.iter().filter(|f| matches!(f.ty, FieldType::Number | FieldType::Currency | FieldType::Progress | FieldType::Rating | FieldType::AutoNumber | FieldType::Formula)).take(12).enumerate() {
                menu = menu.child(field_row(i + 1, &f.name, cur.measure == Some(f.id), f.id, 2, vid));
            }
            menu = menu.child(crate::design::MenuLabel::new(label("分组字段")));
            menu = menu.child(field_row(0, &label("不分组"), cur.dimension.is_none(), 0, 5, vid));
            for (i, f) in t.fields.iter().take(12).enumerate() {
                menu = menu.child(field_row(i + 1, &f.name, cur.dimension == Some(f.id), f.id, 3, vid));
            }
        }
        _ => {}
    }
    menu = menu
        .child(menu_item("tb-vm-new", "plus", label("新建视图"), false).on_click(cx.listener(move |v, _, _, cx| {
            let at = v.popup.as_ref().map(|(p, _)| *p).unwrap_or_default();
            v.popup = None;
            open_new_view_menu(v, at, cx);
        })))
        .child(menu_item("tb-vm-dup", "copy", label("复制视图"), false).on_click(cx.listener(move |v, _, window, cx| { v.popup = None; v.duplicate_view(vid, window, cx); })))
        .child(menu_rule())
        .child({
            // a description makes the row two lines (its icon on the first): only the last-view row has one
            let mut del = menu_item("tb-vm-del", "bin", label("删除视图"), true).disabled(only);
            if only { del = del.description(label("至少要有一个视图")); }
            del.on_click(cx.listener(move |v, _, window, cx| { v.popup = None; v.delete_view(vid, window, cx); }))
        });
    menu.into_any_element()
}

/// The file's tables as tabs at the bottom (飞书's 数据表 bar): every table of the file, the one
/// shown lit, its chevron opening its menu (rename, add, delete), and + for another.
pub(crate) fn table_tabs(v: &TableView, base: &Base, t: &Table, cx: &Context<TableView>) -> AnyElement {
    let mut bar = div().id("tb-tables").flex_none().h(px(40.)).flex().items_center().gap(px(2.)).px(px(10.)).border_t_1().border_color(line()).overflow_hidden();
    for tbl in &base.tables {
        let (id, on) = (tbl.id, tbl.id == t.id);
        let renaming = matches!(v.rename, Some(Rename::Table(x)) if x == id);
        bar = bar.child(div().id(("tb-table", id as usize)).flex_none().h(px(30.)).pl(px(10.)).pr(px(if on && !renaming { 4. } else { 10. }))
            .flex().items_center().gap(px(6.)).rounded(px(6.)).cursor_pointer()
            .when(on, |d| d.bg(Theme::primary_fill_1()))
            .when(!on, |d| d.hover(|s| s.bg(Theme::fill_hover())))
            .child(icon("doc-table", 14., if on { Theme::primary() } else { Theme::icon() }))
            .child(if renaming { rename_frame(div().w(px(130.)).h(px(22.)).px(px(6.)), cx).child(div().flex_1().child(v.aux.clone())).into_any_element() }
                else { div().max_w(px(180.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(if on { Theme::primary() } else { Theme::text() }).when(on, |d| d.font_weight(FontWeight::MEDIUM)).child(ui_text(tbl.name.clone())).into_any_element() })
            .when(on && !renaming, |d| d.child(div().id("tb-table-more").flex_none().size(px(20.)).rounded(px(4.)).flex().items_center().justify_center().hover(|s| s.bg(Theme::fill_hover_strong()))
                .child(icon("chevron-down", 12., Theme::text_caption()))
                .on_mouse_down(MouseButton::Left, cx.listener(move |v, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    // the tab bar is at the bottom: the menu opens upward from it, as 飞书's does
                    v.open_popup(point(ev.position.x - px(8.), ev.position.y - px(6.)), Popup::TableMenu(id), cx);
                    v.popup_corner = Some(Anchor::BottomLeft);
                }))))
            .on_click(cx.listener(move |v, ev: &ClickEvent, window, cx| {
                if v.rename.is_some() { return; }
                if ev.click_count() >= 2 { v.begin_rename(Rename::Table(id), window, cx); } else { v.show_table(id, window, cx); }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |v, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                v.open_popup(point(ev.position.x, ev.position.y - px(6.)), Popup::TableMenu(id), cx);
                v.popup_corner = Some(Anchor::BottomLeft);
            })));
    }
    bar = bar.child(div().flex_1());
    bar = bar.child(icon_button("tb-table-add", "plus", false).tip_above(crate::settings::text("新建数据表"), None).on_click(cx.listener(|v, _, window, cx| v.add_table(window, cx))));
    bar.into_any_element()
}

/// A table tab's menu.
fn table_menu(v: &TableView, base: &Base, tid: TableId, _pos: Point<Pixels>, cx: &Context<TableView>) -> AnyElement {
    let Some(tbl) = base.table(tid) else { return div().into_any_element() };
    let close = |v: &mut TableView, window: &mut Window, cx: &mut Context<TableView>| v.close_popup(window, cx);
    let many = base.tables.len() > 1;
    shell("tb-table-menu", crate::design::menu_w::SM, v.popup_room(), cx)
        .child(menu_item("tb-tm-rename", "pen-line", label("重命名数据表"), false).on_click(cx.listener(move |v, _, window, cx| { v.popup = None; v.begin_rename(Rename::Table(tid), window, cx); })))
        .child(menu_item("tb-tm-add", "plus", label("新建数据表"), false).on_click(cx.listener(|v, _, window, cx| { v.popup = None; v.add_table(window, cx); })))
        .child(menu_item("tb-tm-import", "table-import", label("导入 CSV / Excel…"), false).on_click(cx.listener(|v, _, window, cx| { v.popup = None; v.import_csv_file(window, cx); })))
        .child(menu_rule())
        .child(menu_item("tb-tm-xlsx", "export", label("导出整个数据库为 Excel…"), false).on_click(cx.listener(|v, _, window, cx| { v.popup = None; v.export_xlsx(window, cx); })))
        .child(menu_item("tb-tm-csv", "export", label("导出当前视图为 CSV…"), false).on_click(cx.listener(|v, _, window, cx| { v.popup = None; keys::export_csv(v, window, cx); })))
        .child(menu_rule())
        .child(menu_item("tb-tm-del", "bin", format!("{}「{}」", label("删除数据表"), tbl.name), true).disabled(!many)
            .description(if many { String::new() } else { label("文件里至少要有一张数据表") })
            .on_click(cx.listener(move |v, _, window, cx| { close(v, window, cx); v.remove_table(tid, window, cx); })))
        .into_any_element()
}

/// A table in a page: one line. Left, the data table's mark and its name (a library file's name, or the
/// table's for one made inside the page, which can be renamed here); right, while the pointer is over the
/// block (or a panel of theirs is open), the tools as icons and 全屏.
pub(crate) fn inline_header(v: &TableView, t: &Table, view: &View, cx: &Context<TableView>) -> AnyElement {
    let o = &view.opts;
    let tid = t.id;
    // a library file goes by its name (rename it in the sidebar); one made inside a page sits in .assets under an id, and goes by its table's
    let (name, own) = { let p = &v.state.read(cx).path; if p.components().any(|c| c.as_os_str() == ".assets") { (t.name.clone(), true) } else { (p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), false) } };
    let renaming = matches!(v.rename, Some(Rename::Table(id)) if id == tid);
    let left = div().flex_none().flex().items_center().gap(px(6.)).px(px(4.)).group("tb-in-name")
        .child(img("illus/kinds/datatable.svg").flex_none().size(px(16.)))
        .child(if renaming { rename_box(v, cx).into_any_element() } else {
            div().id("tb-in-name").max_w(px(260.)).h(px(28.)).flex().items_center().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::MEDIUM).child(ui_text(name))
                .when(own, |d| d.cursor_text().on_click(cx.listener(move |v, ev: &ClickEvent, window, cx| if ev.click_count() >= 2 { v.begin_rename(Rename::Table(tid), window, cx); })))
                .into_any_element() })
        .when(own && !renaming, |d| d.child(div().id("tb-in-rename").flex_none().size(px(24.)).rounded(px(4.)).flex().items_center().justify_center().cursor_pointer()
            .invisible().group_hover("tb-in-name", |s| s.visible()).hover(|s| s.bg(Theme::fill_hover()))
            .child(icon("pen-line", 14., Theme::text_caption())).tip_above(crate::settings::text("重命名"), None)
            .on_click(cx.listener(move |v, _, window, cx| v.begin_rename(Rename::Table(tid), window, cx)))));
    let open = v.popup.is_some();
    let right = div().flex_none().flex().items_center().gap(px(4.)).when(!open, |d| d.invisible().group_hover("tb-block", |s| s.visible()))
        .child(tool_icons(v, t, view, false, cx))
        .child(div().flex_none().w(px(1.)).h(px(16.)).mx(px(4.)).bg(line()))
        .child(icon_button("tb-in-full", "maximize", false).tip_above(crate::settings::text("全屏"), None).on_click(cx.listener(|_, _, _, cx| cx.emit(TableEvent::Expand))));
    // an active filter / sort / group shows even at rest: the rows are not all there
    let hint = (!open && (!o.filter.conds.is_empty() || !o.sorts.is_empty() || !o.groups.is_empty())).then(|| div().flex_none().group_hover("tb-block", |s| s.invisible())
        .size(px(6.)).rounded_full().bg(crate::design::color::foreground()));
    // the dot sits where the tools will appear, at the right end
    div().id("tb-inline-head").flex_none().h(px(INLINE_HEAD_H)).flex().items_center().justify_between()
        .child(left).child(div().relative().flex_none().flex().items_center().child(right).children(hint.map(|h| div().absolute().right(px(4.)).top(px(11.)).child(h))))
        .into_any_element()
}

/// The rename box: the name, all of it selected, in `rename_frame`.
pub(crate) fn rename_box(v: &TableView, cx: &Context<TableView>) -> Div {
    rename_frame(div().flex_none().w(px(160.)).h(px(28.)).px(px(8.)), cx).child(div().flex_1().child(v.aux.clone()))
}

/// The edge of a rename box: a ring drawn as two shadows (a 1pt line and a faint halo) rather than a
/// border, so a box that lands on half a pixel in a page shows the same weight on all four sides.
/// A press anywhere outside it keeps the name typed and ends renaming.
fn rename_frame(d: Div, cx: &Context<TableView>) -> Div {
    let ring = |a: f32, spread: f32, blur: f32| { let mut c = Theme::primary(); c.a = a; BoxShadow { color: c, offset: point(px(0.), px(0.)), blur_radius: px(blur), spread_radius: px(spread), inset: false } };
    d.flex().items_center().rounded(px(crate::design::geo().tool_r)).bg(Theme::bg_body()).shadow(vec![ring(0.9, 1., 0.5), ring(0.15, 3., 1.)])
        .on_mouse_down_out(cx.listener(|v, _, _, cx| v.finish_rename(true, cx)))
}


/// 表内搜索: a box at the top right of the view, with the match count and ‹ ›.
pub(crate) fn find_bar(v: &TableView, cx: &Context<TableView>) -> Option<AnyElement> {
    let f = v.find.as_ref()?;
    let n = f.hits.len();
    let empty = v.find_input.read(cx).text.is_empty();
    let step = |id: &'static str, glyph: &'static str, by: i32| mini_btn(id, glyph).on_click(cx.listener(move |v, _, _, cx| v.find_step(by, cx)));
    Some(div().absolute().top(px(8.)).right(px(16.)).child(crate::design::Popover::new("tb-findbar").occlude().h(px(40.)).w(px(320.)).px(px(10.)).flex().items_center().gap(px(6.))
        .child(icon("search", 14., Theme::text_placeholder()))
        .child(div().flex_1().min_w_0().child(v.find_input.clone()))
        .child(div().flex_none().text_size(px(12.)).text_color(Theme::text_caption()).child(if empty { String::new() } else if n == 0 { label("无结果") } else { format!("{}/{n}", f.at + 1) }))
        .child(step("tb-find-prev", "chevron-left", -1)).child(step("tb-find-next", "chevron-right", 1))
        .child(mini_btn("tb-find-close", "x").on_click(cx.listener(|v, _, window, cx| v.close_find(window, cx))))).into_any_element())
}

/// Rows are ticked: how many, and what can be done with them.
pub(crate) fn selection_bar(v: &TableView, _t: &Table, cx: &Context<TableView>) -> Option<AnyElement> {
    let n = v.rows_sel.len();
    if n == 0 { return None; }
    let btn = |id: &'static str, glyph: &'static str, text: &str, danger: bool| ghost_btn(id, glyph, label(text)).variant(if danger { crate::design::ButtonVariant::Destructive } else { crate::design::ButtonVariant::Ghost });
    Some(div().absolute().bottom(px(16.)).left_0().right_0().flex().justify_center().child(crate::design::Popover::new("tb-selbar").occlude().h(px(44.)).px(px(12.)).flex().items_center().gap(px(8.))
        .child(div().text_color(Theme::text()).child(crate::localized_count!(n, "已选 {n} 条记录", "{n} record selected", "{n} records selected")))
        .child(div().w(px(1.)).h(px(16.)).bg(Theme::line_divider()))
        .child(btn("tb-sel-dup", "copy", "创建副本", false).on_click(cx.listener(|v, _, _, cx| { let (tid, ids) = (v.table, v.rows_sel.iter().copied().collect::<Vec<_>>()); v.edit(cx, |d| d.duplicate_records(tid, &ids)); })))
        .child(btn("tb-sel-del", "bin", "删除", true).on_click(cx.listener(|v, _, window, cx| delete_rows(v, window, cx))))
        .child(btn("tb-sel-none", "x", "取消选择", false).on_click(cx.listener(|v, _, _, cx| { v.rows_sel.clear(); cx.notify(); })))).into_any_element())
}

/// The file changed on disk while this copy had edits of its own: saving waits here, with the
/// two ways out — read the disk's version (dropping these edits), or save over it.
pub(crate) fn conflict_bar(v: &TableView, cx: &Context<TableView>) -> Option<AnyElement> {
    let state = v.state.clone();
    if state.read(cx).conflict.is_none() { return None; }
    let line = div().flex_none().px(px(12.)).py(px(6.)).flex().items_center().gap(px(8.))
        .border_b(px(1.)).border_color(Theme::line_divider())
        .child(div().flex_1().min_w_0().text_color(Theme::text_caption()).child(crate::settings::text("这个文件在磁盘上被改过了，你的修改还没有保存")))
        .child(ghost_btn("tb-conflict-reload", "restore", label("重新载入磁盘版本")).on_click(cx.listener(move |_, _, _, cx| state.update(cx, |s, cx| s.reload_discard(cx)))))
        .child(ghost_btn("tb-conflict-save", "check", label("仍然覆盖保存")).on_click(cx.listener(|v, _, _, cx| v.state.update(cx, |s, cx| s.force_write(cx)))));
    Some(line.into_any_element())
}

/// Delete the ticked rows, or else the rows of the selected cells.
pub(crate) fn delete_rows(v: &mut TableView, window: &mut Window, cx: &mut Context<TableView>) {
    let ids = target_rows(v, None, cx);
    notes::remove_records(v, ids, window, cx);
}

/// The rows an action is about: the ticked ones, else those of the cell range, else `rec`.
fn target_rows(v: &TableView, rec: Option<RecId>, cx: &App) -> Vec<RecId> {
    if !v.rows_sel.is_empty() && rec.is_none_or(|r| v.rows_sel.contains(&r)) { return v.rows_sel.iter().copied().collect(); }
    let st = v.state.read(cx);
    let from_range = st.doc.base.table(v.table).and_then(|t| t.view(v.view).map(|view| (t, v.cols(t, view)))).map(|(t, cols)| v.sel_cells(t, &cols).iter().filter_map(|row| row.first().map(|c| c.0)).collect::<Vec<_>>()).unwrap_or_default();
    match rec {
        Some(r) if !from_range.contains(&r) => vec![r],
        _ if from_range.is_empty() => rec.into_iter().collect(),
        _ => from_range,
    }
}

pub(crate) fn add_field(v: &mut TableView, at: Option<usize>, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<TableView>) {
    v.commit_edit(true, window, cx);
    let form = fields::FieldForm::add(v, at, window, cx);
    v.open_popup(pos, Popup::FieldForm(form), cx);
}

pub(crate) fn edit_field(v: &mut TableView, fid: FieldId, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<TableView>) {
    v.commit_edit(true, window, cx);
    let Some(form) = fields::FieldForm::edit(v, fid, window, cx) else { return };
    v.open_popup(pos, Popup::FieldForm(form), cx);
}

fn shell(id: &'static str, w: f32, room: f32, cx: &Context<TableView>) -> crate::design::Popover {
    crate::design::Popover::new(id).occlude().w(px(w)).py(px(4.)).fit(room).on_mouse_down_out(cx.listener(|v, _, window, cx| if v.dropdown.is_none() { v.close_popup(window, cx) }))
}

/// The open popup, hung at its position.
pub(crate) fn popup(v: &TableView, base: &Base, t: &Table, view: &View, _window: &mut Window, cx: &Context<TableView>) -> Option<AnyElement> {
    let (pos, p) = v.popup.as_ref()?;
    let el = match p {
        Popup::FieldMenu(f) => field_menu(v, t, view, *f, *pos, cx),
        Popup::FieldForm(form) => fields::render(v, base, t, form, cx),
        Popup::CellMenu(r) => cell_menu(v, t, view, *r, cx),
        Popup::Select { rec, field, editing } => editors::select_popup(v, t, *rec, *field, *editing, cx),
        Popup::Date { rec, field, year, month } => editors::date_popup(v, t, *rec, *field, *year, *month, cx),
        Popup::Links { rec, field } => editors::links_popup(v, base, t, *rec, *field, cx),
        Popup::Files { rec, field } => editors::files_popup(v, t, *rec, *field, cx),
        Popup::NotePick { rec, field, new } => notes::pick_popup(v, *rec, *field, *new, cx),
        Popup::Panel(panel) => panels::render(v, base, t, view, panel, cx),
        Popup::TableMenu(tid) => table_menu(v, base, *tid, *pos, cx),
        Popup::ViewMenu(vid) => view_menu(v, t, *vid, cx),
        Popup::More => more_menu(v, cx),
    };
    // hung from its button by the corner `hang` gave; at the pointer, by its top left
    Some(deferred(anchored().anchor(v.popup_corner.unwrap_or(Anchor::TopLeft)).position(*pos).snap_to_window_with_margin(px(8.)).child(el)).with_priority(5).into_any_element())
}

/// The list on top of a popup (a form's select boxes).
pub(crate) fn dropdown(v: &TableView, cx: &Context<TableView>) -> Option<AnyElement> {
    let d = v.dropdown.as_ref()?;
    let mut list = crate::design::Popover::new("tb-dropdown").occlude().w(px(d.width)).fit(crate::design::room(d.pos, d.corner).min(320.)).py(px(4.))
        .on_mouse_down_out(cx.listener(|v, _, _, cx| { v.dropdown = None; cx.notify(); }));
    for (i, it) in d.items.iter().enumerate() {
        let pick = d.pick.clone();
        list = list.child(list_row(("tb-drop", i))
            .when_some(it.glyph, |d, g| d.child(icon(g, 15., Theme::icon())))
            .child(match it.tag { Some(slot) => div().flex_1().min_w_0().flex().child(tag(&it.label, slot)), None => div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().when(it.on, |d| d.text_color(crate::design::color::foreground())).child(it.label.clone()) })
            .when(it.on, |d| d.child(icon("check", 14., crate::design::color::foreground())))
            .on_click(cx.listener(move |v, _, window, cx| { v.dropdown = None; pick(v, i, window, cx); cx.notify(); })));
    }
    Some(deferred(anchored().anchor(d.corner).position(d.pos).snap_to_window_with_margin(px(8.)).child(list)).with_priority(6).into_any_element())
}

/// 飞书's column menu.
fn field_menu(v: &TableView, t: &Table, view: &View, fid: FieldId, pos: Point<Pixels>, cx: &Context<TableView>) -> AnyElement {
    let Some(at) = t.fields.iter().position(|f| f.id == fid) else { return div().into_any_element() };
    let cols = v.cols(t, view);
    let col = cols.index(fid).unwrap_or(0);
    let primary = at == 0;
    let title = t.fields.first().map(|f| f.id);
    let picked: Vec<FieldId> = if v.col_sel.len() > 1 && v.col_sel.contains(&fid) { v.col_sel.clone() } else { vec![fid] }.into_iter().filter(|f| Some(*f) != title).collect();
    let frozen_here = cols.frozen == col + 1;
    let tid = t.id;
    let close = |v: &mut TableView, window: &mut Window, cx: &mut Context<TableView>| v.close_popup(window, cx);
    // a new field lands beside this one in the view, whatever the table's own order
    let insert = move |v: &mut TableView, after: bool, window: &mut Window, cx: &mut Context<TableView>| {
        v.popup = None;
        let form = fields::FieldForm::add(v, Some(at + after as usize), window, cx).beside(fid, after);
        v.swap_popup(pos, Popup::FieldForm(form), cx);
    };
    let sort = move |v: &mut TableView, desc: bool, window: &mut Window, cx: &mut Context<TableView>| { v.edit_view(cx, |view| view.opts.sorts = vec![SortBy { field: fid, desc }]); close(v, window, cx); };
    shell("tb-field-menu", crate::design::menu_w::SM, v.popup_room(), cx)
        .child(menu_item("tb-fm-edit", "pen-line", label("修改字段/列"), false).on_click(cx.listener(move |v, _, window, cx| { v.commit_edit(true, window, cx); let Some(form) = fields::FieldForm::edit(v, fid, window, cx) else { return }; v.swap_popup(pos, Popup::FieldForm(form), cx); })))
        .child(menu_item("tb-fm-dup", "copy", label("复制字段/列"), false).on_click(cx.listener(move |v, _, window, cx| { v.edit(cx, |d| d.duplicate_field(tid, fid)); close(v, window, cx); })))
        .child(menu_rule())
        .when(!primary, |d| d.child(menu_item("tb-fm-left", "indent-decrease", label("向左插入字段/列"), false).on_click(cx.listener(move |v, _, window, cx| insert(v, false, window, cx)))))
        .child(menu_item("tb-fm-right", "indent-increase", label("向右插入字段/列"), false).on_click(cx.listener(move |v, _, window, cx| insert(v, true, window, cx))))
        .child(menu_item("tb-fm-freeze", "pin", label(if frozen_here { "取消冻结" } else { "冻结至此字段/列" }), false).on_click(cx.listener(move |v, _, window, cx| {
            v.edit_view(cx, |view| view.opts.frozen = if frozen_here { 0 } else { col + 1 });
            v.scroll.x = 0.;
            close(v, window, cx);
        })))
        .child(menu_rule())
        .child(menu_item("tb-fm-asc", "sort-down", label("按 A 到 Z 排序"), false).on_click(cx.listener(move |v, _, window, cx| sort(v, false, window, cx))))
        .child(menu_item("tb-fm-desc", "sort-down", label("按 Z 到 A 排序"), false).on_click(cx.listener(move |v, _, window, cx| sort(v, true, window, cx))))
        .child(menu_item("tb-fm-filter", "text-search", label("按此字段筛选"), false).on_click(cx.listener(move |v, _, window, cx| {
            v.edit_view(cx, |view| view.opts.filter.conds.push(Cond { field: fid, op: FilterOp::Contains, value: String::new(), date: DateRef::Exact }));
            v.popup = None;
            panels::open(v, panels::Kind::Filter, pos, window, cx);
        })))
        .child(menu_item("tb-fm-group", "view-list", label("按此字段分组"), false).on_click(cx.listener(move |v, _, window, cx| { v.edit_view(cx, |view| view.opts.groups = vec![SortBy { field: fid, desc: false }]); close(v, window, cx); })))
        // with several columns selected (this one among them) hide and delete act on all of them but the title;
        // the title alone: delete shows, dimmed, saying why
        .child(menu_rule())
        .when(picked.is_empty(), |d| d.child(menu_item("tb-fm-del", "bin", label("删除字段/列"), true).disabled(true).description(label("主字段作为记录标题保留"))))
        .when(!picked.is_empty(), |d| { let (n, hide, del) = (picked.len(), picked.clone(), picked.clone()); d
            .child(menu_item("tb-fm-hide", "eye", if n > 1 { crate::localized_format!("隐藏 {n} 个字段", "Hide {n} fields") } else { label("隐藏字段/列") }, false)
                .on_click(cx.listener(move |v, _, window, cx| { let ids = hide.clone(); v.edit_view(cx, |view| view.opts.hidden.extend(ids)); v.col_sel.clear(); close(v, window, cx); })))
            .child(menu_item("tb-fm-del", "bin", if n > 1 { crate::localized_format!("删除 {n} 个字段", "Delete {n} fields") } else { label("删除字段/列") }, true)
                .on_click(cx.listener(move |v, _, window, cx| { close(v, window, cx); notes::remove_fields(v, del.clone(), window, cx); }))) })
        .into_any_element()
}

/// The cell's (row's) right-click menu.
fn cell_menu(v: &TableView, t: &Table, view: &View, rec: RecId, cx: &Context<TableView>) -> AnyElement {
    let tid = t.id;
    let n = target_rows(v, Some(rec), cx).len();
    let manual = view.opts.sorts.is_empty() && view.opts.groups.is_empty();
    let insert = move |v: &mut TableView, below: bool, window: &mut Window, cx: &mut Context<TableView>| {
        let (with, first) = { let st = v.state.read(cx); let t = st.doc.base.table(tid); (t.zip(t.and_then(|t| t.view(v.view))).map(|(t, view)| query::defaults_for(t, view, None)).unwrap_or_default(), t.and_then(|t| t.view(v.view).and_then(|view| t.visible_fields(view).first().map(|f| f.id)))) };
        // with a range (or rows ticked) the new row goes above the first of them or below the last, not beside the one clicked
        let rows = target_rows(v, Some(rec), cx);
        let ids = v.edit(cx, |d| {
            let at = d.base.table(tid).and_then(|t| { let at = rows.iter().filter_map(|r| t.index_of(*r)); if below { at.max() } else { at.min() } }).map(|i| i + below as usize);
            d.add_records(tid, at, 1, &with)
        });
        if let (Some(id), Some(f)) = (ids.first(), first) { v.sel = Some(Sel { anchor: (*id, f), head: (*id, f) }); }
        v.close_popup(window, cx);
    };
    shell("tb-cell-menu", crate::design::menu_w::SM, v.popup_room(), cx)
        .when(manual, |d| d
            .child(menu_item("tb-cm-up", "plus", label("向上插入 1 行"), false).on_click(cx.listener(move |v, _, window, cx| insert(v, false, window, cx))))
            .child(menu_item("tb-cm-down", "plus", label("向下插入 1 行"), false).on_click(cx.listener(move |v, _, window, cx| insert(v, true, window, cx))))
            .child(menu_rule()))
        .child(menu_item("tb-cm-open", "expand", label("查看详情"), false).on_click(cx.listener(move |v, _, window, cx| { v.popup = None; record::open(v, rec, window, cx); })))
        // on a 笔记 cell: point it at a note the library has
        .when_some(v.sel.map(|s| s.head).filter(|c| c.0 == rec && t.field(c.1).is_some_and(|f| f.ty == FieldType::Note) && notes::allowed(v, cx)), |d, cell| {
            let at = v.popup.as_ref().map(|p| p.0).unwrap_or_default();
            d.child(menu_item("tb-cm-note", "link", label("指向已有笔记"), false).on_click(cx.listener(move |v, _, window, cx| notes::open_pick(v, cell, at, false, window, cx))))
        })
        .child(menu_item("tb-cm-copy", "copy", label("复制"), false).on_click(cx.listener(|v, _, window, cx| { keys::copy(v, false, cx); v.close_popup(window, cx); })))
        .child(menu_item("tb-cm-paste", "file-text", label("粘贴"), false).on_click(cx.listener(|v, _, window, cx| { keys::paste(v, cx); v.close_popup(window, cx); })))
        .child(menu_item("tb-cm-dup", "copy", label("创建副本"), false).on_click(cx.listener(move |v, _, window, cx| { let ids = target_rows(v, Some(rec), cx); v.edit(cx, |d| d.duplicate_records(tid, &ids)); v.close_popup(window, cx); })))
        .child(menu_rule())
        .child(menu_item("tb-cm-del", "bin", if n > 1 { crate::localized_format!("删除 {n} 条记录", "Delete {n} records") } else { label("删除记录") }, true).on_click(cx.listener(move |v, _, window, cx| {
            let ids = target_rows(v, Some(rec), cx);
            v.close_popup(window, cx);
            notes::remove_records(v, ids, window, cx);
        })))
        .into_any_element()
}

fn more_menu(v: &TableView, cx: &Context<TableView>) -> AnyElement {
    shell("tb-more-menu", crate::design::menu_w::SM, v.popup_room(), cx)
        .child(menu_item("tb-mm-xlsx", "export", label("导出整个数据库为 Excel…"), false).on_click(cx.listener(|v, _, window, cx| { v.close_popup(window, cx); v.export_xlsx(window, cx); })))
        .child(menu_item("tb-mm-export", "export", label("导出当前视图为 CSV"), false).on_click(cx.listener(|v, _, window, cx| { v.close_popup(window, cx); keys::export_csv(v, window, cx); })))
        .child(menu_item("tb-mm-md", "copy", label("复制为 Markdown 表格"), false).on_click(cx.listener(|v, _, window, cx| { keys::copy(v, true, cx); v.close_popup(window, cx); })))
        .into_any_element()
}

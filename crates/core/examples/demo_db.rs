//! Build a demo 数据库 for local-fs: 5 tables, 50–60 rows each, with 关联,
//! 查找引用 (through a link and by conditions), formulas, selects, dates and
//! a few views. `demo_db <out.sqlite>`.

use fdl_core::table::{
    field, Base, BaseOp, Cond, DateRef, Doc, FieldOpts, FieldType, FilterOp, LookupCond, LookupOp,
    NumberStyle, Rollup, SelectOption, SortBy, TableId, Value, ViewKind,
};

const DAY: i64 = 86_400_000;
/// 2025-01-01T00:00:00Z
const START: i64 = 1_735_689_600_000;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); self.0 >> 33 }
    fn range(&mut self, lo: i64, hi: i64) -> i64 { lo + (self.next() as i64).rem_euclid(hi - lo + 1) }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T { &v[(self.next() as usize) % v.len()] }
    fn day(&mut self, from: i64, to: i64) -> i64 { START + self.range(from, to) * DAY + self.range(8, 19) * 3_600_000 }
}

fn table(doc: &mut Doc, name: &str, primary: &str) -> TableId {
    // like 新建's blank table but with one column and no rows: the demo makes its own
    let mut t = doc.base.blank_table_in(name, primary, field::now());
    t.fields.truncate(1);
    t.fields[0].name = primary.to_string();
    t.records.clear();
    t.next_auto = 1;
    let (id, at) = (t.id, doc.base.tables.len());
    doc.run(vec![BaseOp::InsertTable { at, table: Box::new(t) }]);
    id
}

fn add(doc: &mut Doc, t: TableId, name: &str, ty: FieldType, opts: FieldOpts) -> u64 {
    doc.add_field(t, None, name, ty, opts).expect("field")
}

fn selects(doc: &mut Doc, names: &[&str]) -> FieldOpts {
    let mut o = FieldOpts::default();
    for (i, n) in names.iter().enumerate() {
        o.options.push(SelectOption { id: doc.base.new_id(), name: (*n).to_string(), color: (i % 10) as u8 });
    }
    o
}

fn add_sel(doc: &mut Doc, t: TableId, name: &str, ty: FieldType, names: &[&str]) -> u64 {
    let o = selects(doc, names);
    add(doc, t, name, ty, o)
}

fn one(doc: &Doc, t: TableId, f: u64, name: &str) -> Value {
    let id = doc.base.table(t).and_then(|t| t.field(f)).and_then(|f| f.option_named(name)).expect("option").id;
    Value::Select(vec![id])
}

fn many(doc: &Doc, t: TableId, f: u64, names: &[&str]) -> Value {
    let field = doc.base.table(t).and_then(|t| t.field(f)).expect("field");
    Value::Select(names.iter().filter_map(|n| field.option_named(n).map(|o| o.id)).collect())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).unwrap_or_else(|| "local-fs-demo.sqlite".into());
    let mut rng = Rng(20251203);
    let mut doc = Doc::new(Base::default());

    // ------ 成员 (50) ------
    let members = table(&mut doc, "成员", "姓名");
    let m_name = doc.base.table(members).unwrap().fields[0].id;
    let m_dept = add_sel(&mut doc, members, "部门", FieldType::SingleSelect, &["销售部", "市场部", "产品部", "技术部", "客服部"]);
    let m_role = add_sel(&mut doc, members, "角色", FieldType::MultiSelect, &["经理", "主管", "专员", "助理", "实习生"]);
    let m_join = add(&mut doc, members, "入职日期", FieldType::Date, FieldOpts { date: fdl_core::table::DateFmt::Dash, ..Default::default() });
    let m_mail = add(&mut doc, members, "邮箱", FieldType::Email, FieldOpts::default());
    let m_phone = add(&mut doc, members, "电话", FieldType::Phone, FieldOpts::default());
    let m_on = add(&mut doc, members, "在职", FieldType::Checkbox, FieldOpts::default());

    let surnames = ["王", "李", "张", "刘", "陈", "杨", "黄", "赵", "吴", "周", "徐", "孙", "马", "朱", "胡", "郭", "何", "高", "林", "罗", "郑", "梁", "谢", "宋", "唐", "许", "韩", "冯", "邓", "曹"];
    let given = ["子涵", "雨桐", "浩然", "思远", "梓萱", "嘉怡", "宇航", "若曦", "俊杰", "欣怡", "明轩", "诗涵", "一鸣", "佳琪", "天佑", "梦洁", "文博", "雅静", "博文", "晓彤", "晨曦", "家豪", "思琪", "泽宇", "雨欣", "皓轩", "可欣", "志强", "静怡", "昊然", "梓豪", "欣妍", "明哲", "诗琪", "俊熙", "嘉豪", "雨萌", "子轩", "婉清", "振宇"];
    let depts = ["销售部", "市场部", "产品部", "技术部", "客服部"];
    let roles = ["经理", "主管", "专员", "助理", "实习生"];
    let member_ids = doc.add_records(members, None, 50, &[]);
    let mut cells: Vec<(u64, u64, Value)> = vec![];
    let mut names_seen = std::collections::HashSet::new();
    for (i, rid) in member_ids.iter().enumerate() {
        let mut name = format!("{}{}", surnames[(i * 7 + 3) % surnames.len()], given[(i * 11 + 5) % given.len()]);
        while !names_seen.insert(name.clone()) { name.push('悦'); }
        cells.push((*rid, m_name, Value::Text(name.clone())));
        cells.push((*rid, m_dept, one(&doc, members, m_dept, depts[i % depts.len()])));
        let mut rs = vec![roles[i % roles.len()]];
        if i % 5 == 0 { rs.push(roles[(i + 2) % roles.len()]); }
        cells.push((*rid, m_role, many(&doc, members, m_role, &rs)));
        cells.push((*rid, m_join, Value::Date(rng.day(-2200, -120))));
        cells.push((*rid, m_mail, Value::Text(format!("member{:02}@local-fs.cn", i + 1))));
        cells.push((*rid, m_phone, Value::Text(format!("138{:08}", 10000000 + i * 137))));
        cells.push((*rid, m_on, Value::Bool(i % 17 != 0)));
    }
    doc.set_cells(members, cells);

    // ------ 客户 (60) ------
    let customers = table(&mut doc, "客户", "客户名称");
    let c_name = doc.base.table(customers).unwrap().fields[0].id;
    let c_no = add(&mut doc, customers, "客户编号", FieldType::Number, FieldOpts { precision: Some(0), ..Default::default() });
    let c_ind = add_sel(&mut doc, customers, "行业", FieldType::SingleSelect, &["互联网", "制造业", "零售", "金融", "教育", "医疗"]);
    let c_lvl = add_sel(&mut doc, customers, "级别", FieldType::SingleSelect, &["A", "B", "C"]);
    let c_region = add_sel(&mut doc, customers, "地区", FieldType::SingleSelect, &["华东", "华北", "华南", "西南", "华中"]);
    let c_manager = add(&mut doc, customers, "客户经理", FieldType::Link, FieldOpts { link_table: Some(members), ..Default::default() });
    let c_since = add(&mut doc, customers, "合作开始", FieldType::Date, FieldOpts { date: fdl_core::table::DateFmt::Dash, ..Default::default() });
    let c_stars = add(&mut doc, customers, "客户评分", FieldType::Rating, FieldOpts { max: 5, ..Default::default() });
    let c_note = add(&mut doc, customers, "备注", FieldType::Text, FieldOpts::default());

    let cities = ["杭州", "上海", "北京", "深圳", "广州", "成都", "武汉", "南京", "苏州", "西安", "重庆", "天津", "青岛", "宁波", "长沙", "郑州", "合肥", "福州", "厦门", "济南"];
    let brands = ["云启", "星河", "蓝海", "远景", "智联", "博远", "恒信", "新程", "华创", "德胜", "瑞丰", "天合", "启明", "嘉禾", "汇通", "unicorn", "锐奇", "盛达", "安泰", "广联"];
    let suffixes = ["科技有限公司", "实业有限公司", "贸易有限公司", "信息技术有限公司", "教育科技有限公司"];
    let inds = ["互联网", "制造业", "零售", "金融", "教育", "医疗"];
    let regions = ["华东", "华北", "华南", "西南", "华中"];
    let customer_ids = doc.add_records(customers, None, 60, &[]);
    let mut cells: Vec<(u64, u64, Value)> = vec![];
    let mut used = std::collections::HashSet::new();
    for (i, rid) in customer_ids.iter().enumerate() {
        let name = format!("{}{}{}", cities[i % cities.len()], brands[(i * 7 + (i / cities.len()) * 5) % brands.len()], suffixes[(i * 3 + i / cities.len()) % suffixes.len()]);
        debug_assert!(used.insert(name.clone()), "a company name came twice");
        cells.push((*rid, c_name, Value::Text(name)));
        cells.push((*rid, c_no, Value::Number((1001 + i) as f64)));
        cells.push((*rid, c_ind, one(&doc, customers, c_ind, inds[i % inds.len()])));
        let lvl = if i % 5 == 0 { "A" } else if i % 5 < 3 { "B" } else { "C" };
        cells.push((*rid, c_lvl, one(&doc, customers, c_lvl, lvl)));
        cells.push((*rid, c_region, one(&doc, customers, c_region, regions[i % regions.len()])));
        let n_managers = 1 + (i % 3 == 0) as usize;
        let links: Vec<u64> = (0..n_managers).map(|k| member_ids[(i * 3 + k * 7) % member_ids.len()]).collect();
        cells.push((*rid, c_manager, Value::Links(links)));
        cells.push((*rid, c_since, Value::Date(rng.day(-1500, -30))));
        cells.push((*rid, c_stars, Value::Number(rng.range(2, 5) as f64)));
        if i % 4 == 0 { cells.push((*rid, c_note, Value::Text("重点跟进，季度回访。".into()))); }
    }
    doc.set_cells(customers, cells);

    // ------ 产品 (55) ------
    let products = table(&mut doc, "产品", "产品名称");
    let p_name = doc.base.table(products).unwrap().fields[0].id;
    let p_no = add(&mut doc, products, "产品编号", FieldType::Number, FieldOpts { precision: Some(0), ..Default::default() });
    let p_cat = add_sel(&mut doc, products, "分类", FieldType::SingleSelect, &["数码", "家居", "办公", "户外", "厨房"]);
    let p_price = add(&mut doc, products, "单价", FieldType::Currency, FieldOpts { currency: "¥".into(), precision: Some(2), ..Default::default() });
    let p_stock = add(&mut doc, products, "库存", FieldType::Number, FieldOpts { precision: Some(0), ..Default::default() });
    let p_progress = add(&mut doc, products, "库存进度", FieldType::Progress, FieldOpts { precision: Some(0), ..Default::default() });
    let p_on = add(&mut doc, products, "上架", FieldType::Checkbox, FieldOpts::default());
    let p_stars = add(&mut doc, products, "评分", FieldType::Rating, FieldOpts { max: 5, ..Default::default() });
    let p_date = add(&mut doc, products, "上架日期", FieldType::Date, FieldOpts { date: fdl_core::table::DateFmt::Dash, ..Default::default() });

    let cats = ["数码", "家居", "办公", "户外", "厨房"];
    let pnames = [
        "智能手环", "蓝牙耳机", "便携音箱", "机械键盘", "无线鼠标", "显示器支架", "移动电源", "USB-C 扩展坞", "摄像头", "蓝牙键盘", "降噪耳机", "智能台灯",
        "记忆棉枕", "香薰机", "收纳箱", "折叠衣架", "床头灯", "保温杯", "四件套", "置物架", "懒人沙发", "落地灯", "地毯", "空气净化器",
        "笔记本", "中性笔套装", "文件柜", "桌面收纳盒", "订书机", "白板", "计算器", "标签打印机", "文件夹", "办公椅", "鼠标垫", "会议麦克风",
        "露营帐篷", "登山包", "折叠椅", "保温饭盒", "手电筒", "指南针", "便携水壶", "防潮垫", "望远镜", "急救包", "户外炉具",
        "不粘锅", "刀具套装", "砧板", "密封罐", "厨房秤", "硅胶铲", "咖啡壶", "保鲜盒",
    ];
    let product_ids = doc.add_records(products, None, 55, &[]);
    let mut cells: Vec<(u64, u64, Value)> = vec![];
    let mut product_prices: Vec<f64> = vec![];
    for (i, rid) in product_ids.iter().enumerate() {
        cells.push((*rid, p_name, Value::Text(pnames[i % pnames.len()].to_string())));
        cells.push((*rid, p_no, Value::Number((5001 + i) as f64)));
        // the names are grouped by category: 12 数码, 12 家居, 12 办公, 11 户外, 8 厨房
        let cat = if i < 12 { "数码" } else if i < 24 { "家居" } else if i < 36 { "办公" } else if i < 47 { "户外" } else { "厨房" };
        cells.push((*rid, p_cat, one(&doc, products, p_cat, cat)));
        let price = ((rng.range(29, 1299) * 10) as f64) / 10.;
        product_prices.push(price);
        cells.push((*rid, p_price, Value::Number(price)));
        let stock = rng.range(0, 800);
        cells.push((*rid, p_stock, Value::Number(stock as f64)));
        cells.push((*rid, p_progress, Value::Number((stock as f64 / 800.).min(1.))));
        cells.push((*rid, p_on, Value::Bool(i % 9 != 0)));
        cells.push((*rid, p_stars, Value::Number(rng.range(3, 5) as f64)));
        cells.push((*rid, p_date, Value::Date(rng.day(-400, -5))));
    }
    doc.set_cells(products, cells);

    // ------ 订单 (60) ------
    let orders = table(&mut doc, "订单", "订单号");
    let o_no = doc.base.table(orders).unwrap().fields[0].id;
    doc.change_field(orders, {
        let mut f = doc.base.table(orders).unwrap().field(o_no).unwrap().clone();
        f.ty = FieldType::AutoNumber;
        f.opts = FieldOpts { prefix: "SO-".into(), ..Default::default() };
        f
    });
    let o_customer = add(&mut doc, orders, "客户", FieldType::Link, FieldOpts { link_table: Some(customers), back: Some(0), ..Default::default() });
    let o_date = add(&mut doc, orders, "下单日期", FieldType::Date, FieldOpts { date: fdl_core::table::DateFmt::Dash, time: true, ..Default::default() });
    let o_amount = add(&mut doc, orders, "金额", FieldType::Currency, FieldOpts { currency: "¥".into(), precision: Some(2), ..Default::default() });
    let o_status = add_sel(&mut doc, orders, "状态", FieldType::SingleSelect, &["待付款", "生产中", "已发货", "已完成", "已取消"]);
    let o_channel = add_sel(&mut doc, orders, "渠道", FieldType::SingleSelect, &["线上", "线下", "代理"]);
    let o_created = add(&mut doc, orders, "创建时间", FieldType::CreatedTime, FieldOpts { date: fdl_core::table::DateFmt::Dash, time: true, ..Default::default() });
    let o_note = add(&mut doc, orders, "备注", FieldType::Text, FieldOpts::default());

    // the mirror 订单 in 客户, made with the link above
    let c_orders = doc.base.table(orders).unwrap().field(o_customer).unwrap().opts.back.expect("mirror");
    // 查找引用 through the link
    let o_lvl = add(&mut doc, orders, "客户级别", FieldType::Lookup, FieldOpts { via: Some(o_customer), target: Some(c_lvl), rollup: Rollup::Values, ..Default::default() });
    let o_region = add(&mut doc, orders, "客户地区", FieldType::Lookup, FieldOpts { via: Some(o_customer), target: Some(c_region), rollup: Rollup::Values, ..Default::default() });
    let o_manager = add(&mut doc, orders, "客户经理", FieldType::Lookup, FieldOpts { via: Some(o_customer), target: Some(c_manager), rollup: Rollup::Values, ..Default::default() });
    // 查找引用 through the mirror in 客户: how many orders this customer has
    let c_count = add(&mut doc, customers, "订单数", FieldType::Lookup, FieldOpts { via: Some(c_orders), target: Some(o_amount), rollup: Rollup::CountAll, ..Default::default() });

    let statuses = ["待付款", "生产中", "已发货", "已完成", "已取消"];
    let channels = ["线上", "线下", "代理"];
    let order_ids = doc.add_records(orders, None, 60, &[]);
    let mut cells: Vec<(u64, u64, Value)> = vec![];
    for (i, rid) in order_ids.iter().enumerate() {
        cells.push((*rid, o_customer, Value::Links(vec![customer_ids[(i * 7 + 3) % 40]])));
        cells.push((*rid, o_date, Value::Date(rng.day(-330, 0))));
        cells.push((*rid, o_amount, Value::Number((rng.range(1200, 48000) as f64) * 100. / 100.)));
        cells.push((*rid, o_status, one(&doc, orders, o_status, statuses[(i * 3) % statuses.len()])));
        cells.push((*rid, o_channel, one(&doc, orders, o_channel, channels[i % channels.len()])));
        if i % 6 == 0 { cells.push((*rid, o_note, Value::Text("客户要求分批发货。".into()))); }
    }
    doc.set_cells(orders, cells);
    let _ = o_created;

    // ------ 订单明细 (60) ------
    let details = table(&mut doc, "订单明细", "明细号");
    let d_no = doc.base.table(details).unwrap().fields[0].id;
    doc.change_field(details, {
        let mut f = doc.base.table(details).unwrap().field(d_no).unwrap().clone();
        f.ty = FieldType::AutoNumber;
        f.opts = FieldOpts { prefix: "IT-".into(), ..Default::default() };
        f
    });
    let d_order = add(&mut doc, details, "订单", FieldType::Link, FieldOpts { link_table: Some(orders), ..Default::default() });
    let d_product = add(&mut doc, details, "产品", FieldType::Link, FieldOpts { link_table: Some(products), back: Some(0), ..Default::default() });
    let d_pno = add(&mut doc, details, "产品编号", FieldType::Number, FieldOpts { precision: Some(0), ..Default::default() });
    let d_qty = add(&mut doc, details, "数量", FieldType::Number, FieldOpts { precision: Some(0), ..Default::default() });
    let d_price = add(&mut doc, details, "产品单价", FieldType::Lookup, FieldOpts { via: Some(d_product), target: Some(p_price), rollup: Rollup::Values, ..Default::default() });
    let d_cat = add(&mut doc, details, "产品分类", FieldType::Lookup, FieldOpts { via: Some(d_product), target: Some(p_cat), rollup: Rollup::Values, ..Default::default() });
    let d_sum = add(&mut doc, details, "小计", FieldType::Formula, FieldOpts { formula: "数量 * 产品单价".into(), style: NumberStyle::Thousands, precision: Some(2), ..Default::default() });

    // 查找引用 by condition: each product's total sold, summed over the details
    let p_sold = add(&mut doc, products, "累计销量", FieldType::Lookup, FieldOpts {
        link_table: Some(details), target: Some(d_qty), rollup: Rollup::Sum,
        lookup_conds: vec![LookupCond { left: Some(p_no), op: LookupOp::Equals, right: Some(d_pno) }],
        ..Default::default()
    });

    let detail_ids = doc.add_records(details, None, 60, &[]);
    let mut cells: Vec<(u64, u64, Value)> = vec![];
    let mut product_numbers: Vec<i64> = vec![];
    for (i, _rid) in product_ids.iter().enumerate() {
        product_numbers.push(5001 + i as i64);
    }
    let mut totals: Vec<f64> = vec![0.; order_ids.len()];
    for (i, rid) in detail_ids.iter().enumerate() {
        let order = order_ids[i % order_ids.len()];
        let pi = (i * 7 + 4) % product_ids.len();
        let qty = rng.range(1, 30) as f64;
        totals[i % order_ids.len()] = (qty * product_prices[pi] * 100.).round() / 100.;
        cells.push((*rid, d_order, Value::Links(vec![order])));
        cells.push((*rid, d_product, Value::Links(vec![product_ids[pi]])));
        cells.push((*rid, d_pno, Value::Number(product_numbers[pi] as f64)));
        cells.push((*rid, d_qty, Value::Number(qty)));
    }
    doc.set_cells(details, cells);
    // each order's amount is what its detail costs
    let amounts: Vec<(u64, u64, Value)> = order_ids.iter().zip(totals).map(|(r, v)| (*r, o_amount, Value::Number(v))).collect();
    doc.set_cells(orders, amounts);

    // ------ views ------
    let first = |doc: &Doc, t: TableId| doc.base.table(t).unwrap().views[0].id;
    let (v_members, v_customers, v_products, v_orders, v_details) =
        (first(&doc, members), first(&doc, customers), first(&doc, products), first(&doc, orders), first(&doc, details));
    let rename_view = |doc: &mut Doc, t: TableId, v: u64, name: &str| { doc.edit_view(t, v, |view| view.name = name.to_string()); };
    let add_view = |doc: &mut Doc, t: TableId, name: &str| doc.add_view(t, ViewKind::Grid, name).expect("view");

    rename_view(&mut doc, members, v_members, "成员总览");
    let by_dept = add_view(&mut doc, members, "按部门");
    doc.edit_view(members, by_dept, |v| { v.opts.groups = vec![SortBy { field: m_dept, desc: false }]; v.opts.sorts = vec![SortBy { field: m_name, desc: false }]; });

    rename_view(&mut doc, customers, v_customers, "客户总览");
    let a_list = add_view(&mut doc, customers, "A 级客户");
    doc.edit_view(customers, a_list, |v| {
        v.opts.filter.conds.push(Cond { field: c_lvl, op: FilterOp::Is, value: "A".into(), date: DateRef::default() });
        v.opts.sorts = vec![SortBy { field: c_no, desc: false }];
    });

    rename_view(&mut doc, products, v_products, "产品清单");
    let low_stock = add_view(&mut doc, products, "库存预警");
    doc.edit_view(products, low_stock, |v| {
        v.opts.filter.conds.push(Cond { field: p_stock, op: FilterOp::Lt, value: "100".into(), date: DateRef::default() });
        v.opts.sorts = vec![SortBy { field: p_stock, desc: false }];
    });

    rename_view(&mut doc, orders, v_orders, "全部订单");
    let big = add_view(&mut doc, orders, "大额订单");
    doc.edit_view(orders, big, |v| {
        v.opts.filter.conds.push(Cond { field: o_amount, op: FilterOp::Ge, value: "20000".into(), date: DateRef::default() });
        v.opts.sorts = vec![SortBy { field: o_amount, desc: true }];
        v.opts.frozen = 2;
    });

    rename_view(&mut doc, details, v_details, "订单明细");
    doc.edit_view(details, v_details, |v| v.opts.frozen = 2);

    // one more: a formula-free summary in 客户 would hide fields; keep it simple

    let _ = o_lvl;
    let _ = o_region;
    let _ = o_manager;
    let _ = c_count;
    let _ = d_price;
    let _ = d_cat;
    let _ = d_sum;
    let _ = p_sold;

    // ------ write ------
    let path = std::path::PathBuf::from(&out);
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
    let _ = std::fs::remove_file(&path);
    fdl_core::table::sqlite::create(&path, &doc.base)?;
    println!("wrote {}", path.display());
    for t in &doc.base.tables {
        println!("  {}: {} 行, {} 字段, {} 视图", t.name, t.records.len(), t.fields.len(), t.views.len());
    }
    Ok(())
}

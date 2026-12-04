# local-fs

这是 [quiet-md](https://github.com/s1dashu/quiet-md) 的本地文档 + 数据库版本，名字叫 **local-fs**：

- 保留原版的**侧栏**、文件夹和**文档**（DocxXML 富文本文档）编辑功能；
- 保留并升级**数据库**（多维表格）：多表标签、视图标签、关联、按条件查找引用、CSV 导入；
- 去掉了**画板**和 **Markdown 文件**：新建菜单里没有它们，库里已有的画板和 `.md` 文件也不再显示；
- 换成了 local-fs 的名字和图标；
- **和原版完全分开**：自己的设置、缓存、日志和文件夹列表，自己的文档库（首次启动在「文档」里新建一个空的 `local-fs`），不读原版的 `QUIET_MD_HOME`。

- 仓库：<https://github.com/alexzeng2014/local-fs>
- Windows 版下载（x64）：<https://github.com/alexzeng2014/local-fs/releases/latest>
- 本地源码保留了完整上游历史（`upstream-history` 分支）；`main` 是发布用的快照提交。

## 运行

```
target\release\local-fs.exe
```

打开后是 local-fs 自己的文档库：左侧是侧栏，里面是电脑上的真实文件夹。

- 应用数据（设置、缓存、日志、文件夹列表）在 `%LOCALAPPDATA%\local-fs`；
- 默认文档库是 `文档\local-fs`，第一次启动自动建好，是空的；
- 想用原来的文档：在侧栏「添加文件夹」里把那个文件夹加进来，或者把文件复制进 `文档\local-fs`。原版 Quiet.md 的数据不会被改动。
- 如果要有意指定别的库，用 `LOCAL_FS_HOME` / `LOCAL_FS_FOLDERS`（不认原版的 `QUIET_MD_HOME`）。

- 「新建」菜单里只有**文档**、**数据库**和**文件夹**。
- 打开一个 `.sqlite` 数据库，底部是文件里所有数据表的标签；当前表的标签菜单里可以重命名、新建、**导入 CSV**、删除。
- 顶部一行是当前表的视图标签（表格视图、总分排名等）和字段配置、筛选、分组、排序等工具。

## 多维表格

- **所有数据表**在窗口底部排成标签，点一下就切换；当前表的标签有下拉菜单，可以重命名、新建、导入 CSV、删除；右下角 `+` 直接新建。
- 数据表标签菜单里的「导入 CSV / Excel…」把一个表格导入成当前数据库的新表：
  - `.csv` / `.tsv`：首行是列名，列的类型按内容推断，UTF-8 和 GBK（Excel 在中文 Windows 下的默认编码）都能读；
  - `.xlsx`：**所有工作表**各导入成一张表；日期按单元格格式转换，百分比、货币、千分位和小数位保留；公式一律取 Excel 缓存的结果值，**不会**变成多维表格的公式；没有缓存结果的公式格留空，导入后会提示有几个这样的单元格。
- 每张表的**视图**在顶部排成标签，可以切换、新建、复制、删除（当前视图的箭头或右键标签）；筛选、分组、排序、字段配置、行高、填色都在右上角。
- 「关联」字段：可以选**关联的数据表**、是否**双向关联**、是否**允许关联多条记录**。双向关联会在对方表里建一个回指字段，关掉就移除。
- 「查找引用」字段：和飞书一样先选**需要引用的数据表和字段**，再设置**查找条件**（本表字段、等于 / 不等于 / 包含 / 不包含 / 大于 / 大于等于 / 小于 / 小于等于、对方表字段，可加多条，至少一条），最后选**计算方式**（原样引用 / 去重 / 求和 / 平均值 / 最小值 / 最大值 / 计数（非空） / 计数 / 合并文本）。条件不全时「确定」不可用。
- 旧文件里通过「关联」字段取值的查找引用照旧工作。

## 构建

需要 Rust 和 Visual Studio 的 C++ 生成工具（SQLite 的 Windows 资源需要 `rc.exe`）。

```bat
scripts\build-database.bat
```

产物：`target\release\local-fs.exe`。

## 相对原版的改动

- `src/main.rs`：启动是 local-fs 自己的库（第一次在 `文档\local-fs` 建一个空的）；应用名、窗口标题、应用 ID 改为 local-fs；忽略原版的 `QUIET_MD_HOME`；不再写入上游的开始指南。
- `src/update.rs`、`src/usage.rs`：更新与匿名统计的硬开关（`DISABLED`），连检查和下载入口都直接返回，不可能更新成原版 Quiet。
- 存储路径：设置、缓存、日志、`folders.json`、`library.json`、恢复副本、字体缓存都从 `quiet-md` 改到 `local-fs`。
- `src/entries.rs`：列表里不显示画板和 Markdown 文件。
- `src/folders.rs`：新建菜单去掉 Markdown 和画板。
- `src/editor/menus.rs`：文档里的「画板」块不再提供。
- `src/table/menus.rs`、`src/table/mod.rs`：底部数据表标签、顶部视图标签、表标签菜单（含导入 CSV）。
- `src/table/fields.rs`：关联 / 查找引用可编辑，并支持按条件查找。
- `crates/core/src/table/*`：条件查找、双向关联的建立与移除、CSV 导入、UNC 路径。
- `assets/branding/app-icon.png`、`app-icon.ico`：新图标。
- `build.rs`：Windows 资源里的产品名和可执行文件名改为 local-fs。

## 说明

原项目其余代码（编辑器、主题、导入等）都在；画板和 Markdown 只是从界面入口和列表里去掉，磁盘上的旧文件不会被删除，取消 `src/entries.rs` 里的过滤即可重新显示。

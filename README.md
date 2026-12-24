## 功能介绍
 - 智能解压
    - 单文件时解压至当前文件夹
    - 多文件时解压到当前文件夹下的某个文件夹
    - 压缩包包含密码时,遍历设置的密码,密码正确解压,不正确提示手动输入密码并解压
      - 自带两个密码,上次使用的密码,剪贴板复制的内容(移除了首尾空格和换行)
      - 如不想添加可以直接复制密码然后运行智能解压
      - 自动新增使用过的密码 **2.20+**
      - 动态排序密码 **2.20+**
    - 解压完成后按照指定规则处理压缩后的文件,如重命名,删除
    - 解压嵌套压缩包
      - 文件后缀名符合`ini-ext,extExp` 规则则解压
      - **嵌套压缩包解压后会删除**
 - 智能打开
   - 如果是压缩包则打开,如果不是则显示添加到压缩包界面
 - 压缩
   - 全是文件夹则每个文件夹生成一个压缩包, 否则生成单个压缩包

## 3.6 Kirs.13 Rust

SmartZip **3.6 Kirs.13 Rust** 修正 Kirs.12 的文件安全问题，并补上日志、菜单名称、试密码速度和界面反馈。它不替代、不修改 Kirs.1–Kirs.12 的既有标签或 Release。

### 文件安全

- 嵌套文件夹只检查第一层，不再解开更深层的资源包
- 源文件、嵌套源包、删除规则命中的文件都移入回收站；回收失败时保留原文件
- 分卷永不自动删除
- 内层假压缩包会跳过，外层仍算成功

### 功能与界面

- 日志等级、测试日志、自定义菜单名称和图标开始生效
- 试密码先检查包内最小文件；伪装成图片的嵌套 7z 可以识别
- 压缩支持进度和取消；解压前检查磁盘空间
- 失败、警告和多文件结果使用结果窗口；进度窗口显示速度和剩余时间
- 密码默认隐藏，可搜索和调整顺序；设置页可恢复默认或导入旧配置
- 打开设置和切换标签时不再弹出命令窗口

## 3.6 Kirs.11 照片套殼壓縮包 / Archives with photo extensions

把副檔名是 `.png`、`.jpg` 或 `.jpeg` 的偽裝壓縮包交給「智能解壓」即可，
無需改名。啟用巢狀解壓時，SmartZip 也會辨識檔頭為 RAR、7z 或 ZIP 的這類檔案，
沿用密碼庫與解壓驗證流程。預設會略過正常照片，使用者自己設定的副檔名規則仍適用。

Use Smart Extract on archives named `.png`, `.jpg` or `.jpeg` without renaming them.
With nested extraction enabled, SmartZip also recognizes these files by their
RAR, 7z or ZIP signature and uses the existing password library and verification.
Ordinary photos are skipped by default. Custom extension rules still apply.

## 3.6 Kirs.10 解压结果与速度

SmartZip **3.6 Kirs.10 (30)** 在 Kirs.9 之后补上分卷自解压、大包警告的结果判断，并减少列表捕获和无规则后处理的开销。它不替代、不修改 Kirs.1–Kirs.9 的既有标签或 Release。

### 分卷与结果

- 识别 HaoZip 风格的 SFXV：一个 `.exe` 加按序号排列的 `.NNN.sfxv`。缺卷返回缺失，齐套后去掉自解压头再交给 7-Zip；原分卷不改、不删
- 7zG 对带尾部数据的完成解压返回退出码 2 时，按写出的文件大小和 CRC 判断；核对通过只记为带警告成功，不再一律当成失败
- 列表里长度为 0 且没有 CRC 的普通文件，只要磁盘上确实是 0 字节就接受

### 诊断与速度

- `Wrong password.txt`、`Headers Error.txt` 这类文件名不再被当成密码、文件头或数据错误
- 命令输出捕获改用 1 MiB 管道，申请失败时退回系统默认大小
- 没有重命名或删除规则时，解压后只遍历目录，空目录清理保持原样

## 3.6 Kirs.9 性能与健壮性

SmartZip **3.6 Kirs.9 (29)** 聚焦内部代码质量和启动效率。

### 启动与性能

- MigrateDeprecatedExtExp 消除冗余的二次 ini 读取（每次启动少读 N 次）
- GetWriteIO 缓存 WMI COM 连接，避免错误模式下每秒重建

### 健壮性

- ResolveSevenZipDir 新增注册表探测，自动发现任意位置的 7-Zip 安装
- 诊断日志轮转包裹 try-catch，防止日志写入失败导致解压中断


## 3.6 Kirs.8 多选修复

SmartZip **3.6 Kirs.8 (28)** 修复 Kirs.6 引入的多选文件回归。

### 右键菜单多选

- Kirs.6 改用注册表 %1 传参后，多选文件只取到第一个
- Kirs.8 恢复剪贴板捕获全部选中文件，%1 作为可靠兜底
- 单文件场景保持 %1 路径（避免剪贴板竞态）


## 3.6 Kirs.7 格式扩展与编译修复

SmartZip **3.6 Kirs.7 (27)** 小幅迭代，扩展默认格式支持并修复分发相关的编码问题。

### 默认格式

- 新增 xz、zst（Zstandard）、lzma 到默认解压格式列表（仅影响全新安装）
- 配合 7-Zip-Zstandard 时可直接处理 .zst 压缩包

### 7-Zip 路径探测

- 搜索候选新增 %LOCALAPPDATA%\Programs\7-Zip 等用户级安装路径

### 编译修复

- Contextmenu.ahk 恢复 UTF-8 BOM，修复在非 UTF-8 系统编码下的中文乱码


## 3.6 Kirs.6 路径与诊断体验

SmartZip **3.6 Kirs.6 (26)** 继续补齐日常使用体验，重点解决 7-Zip 路径配置麻烦，以及旧版本对部分 7z 只报“文件头错误”的问题。Kirs.6 是**新的发布线**，发布标签为 `v3.6-kirs.6`；它不替代、不修改 Kirs.1–Kirs.5 的既有标签或 Release。

### 7-Zip 路径

- 启动时若配置路径无效，会自动在常见位置查找可用 7-Zip（含 `C:\Tool\7-Zip-Zstandard`、Program Files、脚本旁目录）
- 找到可用路径后会写回 `zipDir`，下次启动不再重复搜索
- 关于页显示当前检测到的 7-Zip 版本与路径

### 诊断体验

- 对已知压缩扩展名，若 `7z l` 仅返回“不是压缩包”，会再以 `7z t` 做二次探测，尽量给出更具体的原因（文件头损坏 / 截断 / 密码 / 分卷缺失等）
- 启动时清理超过 1 小时的空 `__7z*` 残留临时目录

### 兼容性

- 默认行为与 Kirs.5 兼容
- 所有 Kirs.1–5 的 ini 键和行为保持不变

## 3.6 Kirs.5 体验优化


SmartZip **3.6 Kirs.5 (25)** 在保留 Kirs.4 可信结果的基础上，补齐日常使用的体验细节。Kirs.5 是**新的发布线**，发布标签为 `v3.6-kirs.5`；它不替代、不修改 Kirs.1、Kirs.2、Kirs.3、Kirs.4 的既有标签或 Release。

### 诊断信息增强

- 启动时自动检测 7-Zip 版本并写入诊断日志（此前始终显示 `unknown`）
- 诊断复制和轮转日志现在包含实际的 7-Zip 版本号，便于排错和反馈

### 解压体验

- 新增 `openOutputDir` 设置：成功解压后自动在资源管理器中打开输出目录
- 设置界面"主要"选项卡新增"解压后打开输出目录"复选框
- 临时目录名加入毫秒精度（`A_MSec`），消除同一秒内两次解压的合并风险

### 兼容性

- `openOutputDir` 默认关闭，不影响现有行为
- 所有 Kirs.1-4 的 ini 键和行为保持不变

## 3.6 Kirs.4 可信结果

SmartZip **3.6 Kirs.4 (24)** 以可信结果为发布边界。Kirs.4 是**新的发布线**，发布标签为 `v3.6-kirs.4`；它不替代、不修改 Kirs.1、Kirs.2、Kirs.3 的既有标签或 Release。

### 输出提交与失败隔离

- `outputState` 是输出生命周期的唯一发布依据：只有 `usable` 可用输出才正常提交到目标目录
- 失败输出先移入 `_解压不完整_` 隔离目录并验证；验证成功为 `quarantined`
- 隔离失败为 `quarantine_failed` 时不发布到正常目标，并在诊断中报告仍保留的临时目录，避免把残留误报为可用输出

### 退出码、加密 CRC 与密码

- 7-Zip **退出码 1** 只有在同一进程捕获到可验证的 warning 证据时才归为警告；不能用后续进程的文本替前一进程证明成功
- 有加密证据的 CRC / Data Error 可能是密码错误或数据损坏，可提供一次密码重试；普通 CRC 不提供密码重试
- 加密 CRC 重试仍未解决时保持歧义诊断，不武断归类为单纯密码错误或单纯损坏
- 批量模式始终非交互，不弹出密码输入；需要密码的项目记入失败摘要后继续处理其他任务

### 设置与生产边界

- `test` 表示可选的完整性测试；即使关闭，任何配置的源包处理前仍会执行完整测试
- 分卷说明“任一卷从首卷开始、同组只处理一次”；`partSkip` 仅为兼容键，不再表示静默跳过非首卷
- `delSource` / `delWhenHasPass` 的“删除源包”实际是满足安全门后**移入回收站**，不是永久删除
- 生产源码和生产构建不包含测试钩子；测试回调仅在隔离的 TEMP 集成副本中注入

## 3.6 Kirs.3 便利与恢复

SmartZip **3.6 Kirs.3 (23)** 在保留 Kirs.2 安全解压流水线的前提下，补齐日常便利与恢复体验。Kirs.3 是**新的发布线**，不替代、不修改已发布的 Kirs.1 / Kirs.2 标签或 Release。

### 分卷选择与同组一次

- 选中完整分卷组中的**任一卷**（含非首卷）时，规范化到**首卷**后解压；同组多选只处理一次
- 分卷不完整 → 分类为 `MISSING_VOLUME`，诊断可**定位首卷**
- 分卷成员**永不自动删除**（成功或失败均保留）
- 兼容 `.exe + .001.sfxv + .002.sfxv ...` 这类 SFXV 分卷：会跳过首个自解压 stub，同一次任务只合并一次，探测、密码重试和解压共用临时 7z；原卷不改不删，但需要额外临时空间，合并前检查剩余空间

### Pattern D 数字后缀证据

- `report.2024` 这类普通数字后缀**不是**分卷
- `data.001`、`archive.7z.001` 等才作为分卷证据

### 密码诊断与重试

- 密码相关诊断窗口保持打开，直到关闭/取消或**成功重试**
- 成功重试后从共享正常流水线（test / extract / finalize）**恢复一次**，不复制第二套解压路径
- 恢复预算耗尽后，不再提供误导性的第二次密码重试

### 批量摘要

- 结束汇总最多列出 **3 个**失败 basename，超出显示精确溢出数量
- 汇总与诊断不写完整路径、不写密码

### 源包与部分输出

- 仅干净 `OK` 才允许按配置回收源包；`OK_WITH_WARNING` / 失败 / 取消一律保留
- 失败且有部分输出时移入 `_解压不完整_` 目录并保留

### 生产构建与测试钩子

- 生产源码与生产构建**不包含** `IntegrationTestHook`；集成测试仅在 TEMP 注入钩子

### 测试引擎

当前集成与冒烟验证使用：

```text
C:\Tool\7-Zip-Zstandard\7z.exe
```

（7-Zip 26.02 ZS）。

## 3.6 Kirs.2 安全解压流水线（历史保留）

SmartZip **3.6 Kirs.2 (22)** 使用安全优先（safety-first）的解压流水线，不再用输出大小百分比判断成功。本节为历史文档，**不被 Kirs.3 替换或删除**。

### 状态流

每个顶层压缩包按固定顺序处理：

1. **list / 探测** — `7z l -slt` 识别格式、加密与分卷
2. **test / 完整性测试** — 需要处理源包或用户启用 `test` 时执行 `7z t`
3. **extract-to-isolated-temp** — 解压到隔离临时目录
4. **finalize** — 仅在干净成功时提交到目标目录；失败则隔离部分输出

### 源包安全门

- **只有干净 `OK`**（探测、必要测试、正式解压均为干净成功）才允许按配置回收源包（回收站，非永久删除）
- **`OK_WITH_WARNING`、任何失败、取消**一律保留源包
- 分卷组**永不自动删除**任何卷

### 部分输出

失败且临时目录有内容时，整体移到：

```text
<压缩包名>_解压不完整_<yyyyMMdd-HHmmss>
```

目录内含 UTF-8 `SmartZip-诊断.txt`（状态、阶段、退出码、脱敏错误摘要；不含密码）。

### 分卷

- 选中非首卷且首卷存在时，**规范化到第一卷**后再处理
- 同组多卷批量选择只生成一个任务
- **所有分卷成员始终保留**，不因成功或失败自动删除

### 诊断分类

下列状态相互区分，不再把 `Headers Error` 一律当成损坏：

| 状态 | 含义 |
|------|------|
| `HEADER_CORRUPT` | 文件头损坏 |
| `TRUNCATED` | 截断 / Unexpected end of archive |
| `DATA_CORRUPT` | CRC / Data Error |
| `WRONG_PASSWORD` | 密码错误 |
| `MISSING_VOLUME` | 缺卷 |
| `UNSUPPORTED_METHOD` | 不支持的方法或特性 |
| `NOT_ARCHIVE` | 不是压缩包 |

### 诊断界面与批量

- 单任务：`SmartZip 未完成解压` / `SmartZip 解压警告`
- 按钮：打开部分文件目录、重新输入密码、定位首卷、使用 7-Zip 打开、**复制脱敏诊断信息**、关闭
- 批量：后续任务继续；结束时**一次汇总**（成功 / 警告 / 失败 / 跳过）

### 日志与密码脱敏

- 日志：`SmartZip-diagnostics.log`（轮转 `.1` / `.2`，约 1 MiB）
- 所有密码参数记为 `-p***`；不记录密码候选、输入框或剪贴板原文
- “复制脱敏诊断信息”默认只含文件名，不含完整路径

### 测试引擎

当前集成与冒烟验证使用：

```text
C:\Tool\7-Zip-Zstandard\7z.exe
```

（7-Zip 26.02 ZS）。Kirs.2 是在 **Kirs.1 之上**的可靠性增强版本发布线；**不替代或替换**已发布的 Kirs.1 标签/Release。

### 恢复建议

1. 取得完整源包或全部分卷
2. 重试正确密码（或使用“重新输入密码”）
3. 用 7-Zip 直接打开核对
4. 检查 `_解压不完整_` 目录中的部分结果与 `SmartZip-诊断.txt`
5. 使用“复制脱敏诊断信息”反馈问题（不会泄露密码）

## 设置方式
 - 直接运行 `SmartZip.exe` 会显示设置界面 **3.0+**
 - **建议清空所有 `password` `rename` `delete` 然后按照需求添加**
 - 可批量从`tx`t或旧版本`ini`设置中导入密码  **3.0+**
 - 更多自定义请直接编辑ini,参考以下链接设置,后续可能不再更新ini文档
     - [INI设置](ini.md)

## 运行方式
 - 如果启用了右键,可在资源管理器中右键文件使用
    - 右键实现方式不完美
       - 由于右键菜单单次只能传递一个文件,传递多文件过于复杂
       - 目前方法为在当前窗口发送 复制(Ctrl+C) 快捷键,可能会扰乱剪贴板
       -  右键菜单有15个文件限制,解除限制访问下方链接按说明操作
          - [context-menus-shortened-select-over-15-files](https://docs.microsoft.com/zh-cn/troubleshoot/windows-client/shell-experience/context-menus-shortened-select-over-15-files)
 - 右键发送到菜单 **2.14+**
    - 不影响剪贴板
    - 不受15个文件限制影响
    - 如使用资源管理器可用此代替
    - 缺点是在二级目录里
 - 通过直接传递参数运行(推荐但比较繁杂)
   - 智能解压: `SmartZip.exe  x  file1 file2 file3 ....`
   - 手动指定编码解压: `SmartZip.exe  xc  file1 file2 file3 ....`
   - 使用7-zip打开: `SmartZip.exe  o  file1`
   - 压缩: `SmartZip.exe  a  file1 file2 file3 ....`
 - Directory Opus 示例
   - 智能解压: `SmartZip.exe x {allfilepath}`
   - 手动指定编码解压: `SmartZip.exe xc {allfilepath}`
   - 使用7-zip打开: `SmartZip.exe o {allfilepath} `
   - 压缩: `SmartZip.exe a {allfilepath} `
 - 向 `Contextmenu.exe` 传递参数或直接运行
    - 它会在运行时执行复制,然后将其传给主脚本执行
    - 选中文件然后以快捷键或其他方法调用`Contextmenu.exe`
    - 无参时默认智能解压
   - 智能解压: `Contextmenu.exe  x`
   - 手动指定编码解压: `Contextmenu.exe  xc`
   - 使用7-zip打开: `Contextmenu.exe  o`
   - 压缩: `Contextmenu.exe  a`
 - 直接运行 `SmartZip.exe` 然后拖拽文件到界面上会触发智能解压 **3.0+**
 - 拖拽文件到 `SmartZip.exe` 上会触发智能解压

## 提示
 - **更新版本建议备份 ini以防出错**

## 预览图
 - 设置界面

![set](pic/set.gif)

 - 手动指定编码解压界面

![xc](pic/xc.jpg)

 - 右键菜单界面

![menu](pic/menu.jpg)

 - 批量解压界面

![addZip](pic/addZip.jpg)

 - 批量压缩界面

![unZip](pic/unZip.jpg)


## 相关链接
  - [7-zip](https://www.7-zip.org/)
    - 测试基于 7-Zip 26.02 ZS（Zstandard）版本
  - [小众软件](https://www.appinn.com/smartzip-for-7zip/)
  - [小众软件发现频道](https://meta.appinn.net/t/topic/33555)

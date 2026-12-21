# SmartZip Rust

SmartZip 的 Rust 重写版。解压、压缩和打开仍然调用本机 7-Zip（推荐 7-Zip Zstandard），
设置文件沿用原版的 `SmartZip.ini`，原版的段落和键都会保留。

## 使用

- 双击 `SmartZip.exe`：打开设置窗口（与原版相同的六个标签页）
- 拖压缩包到 `SmartZip.exe` 或设置窗口：智能解压
- 右键菜单 / 发送到：在设置的“关联”页注册，右键多选会合并成一次处理
- 命令行：`SmartZip.exe x|xc|o|a 文件...`

## 与原版 AutoHotkey 版本相比

- 小包和中等压缩包解压快 20 倍以上（启动开销从约 1 秒降到几十毫秒）
- 大压缩包显示进度窗口，可以取消，取消后不留半成品
- 密码库都试错时弹框输入；剪贴板和上次使用的密码优先尝试；按使用次数排序
- 失败原因用中文说明；部分解出的文件放进 `_解压不完整_` 文件夹
- 7-Zip 报警告时照常解压，但保留源文件
- “解压后打开输出目录”只会在资源管理器中选中文件，不会运行它

## 构建

需要 Rust 的 `x86_64-pc-windows-gnu` 工具链和 MinGW（提供 `gcc` 与 `windres`）。
工程路径含中文时，请把 `CARGO_TARGET_DIR` 设到纯英文路径。

```powershell
$env:CARGO_TARGET_DIR = "$env:TEMP\smartzip-rs-target"
cargo +stable-x86_64-pc-windows-gnu test --manifest-path .\rust\Cargo.toml -- --test-threads=1
cargo +stable-x86_64-pc-windows-gnu build --release --manifest-path .\rust\Cargo.toml
```

测试需要 `C:\Tool\7-Zip-Zstandard\7z.exe`。

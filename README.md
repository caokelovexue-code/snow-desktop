# Snow 售后客服工作台（本地桌面版）

完全本地的 Windows 应用：逻辑对齐原 Cloudflare Worker 版，数据存本机 SQLite + 文件，支持分类导出/一键导入，以及 GitHub Releases 应用内更新。

默认账号：`admin` / `snow123456`

## 开发

```bash
cd snow-desktop
npm install
npm run tauri dev
```

## 打包 exe（NSIS 安装包）

```bash
# 签名私钥（发更新必须）
# PowerShell:
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content -Raw .\keys\snow.key)
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "snow-dev-key"

npm run tauri build
```

产物一般在：

`src-tauri/target/release/bundle/nsis/`

## 应用内更新（GitHub Releases）

1. 把仓库推到 GitHub，把 `src-tauri/tauri.conf.json` 里 updater 的 `endpoints` 改成你的地址，例如：
   `https://github.com/<你的用户名>/<仓库>/releases/latest/download/latest.json`
2. 在 GitHub Secrets 配置：
   - `TAURI_SIGNING_PRIVATE_KEY`：`keys/snow.key` 文件全文
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`：生成密钥时的密码（当前开发密钥为 `snow-dev-key`）
3. 打 tag 发版，或手动跑 Actions：`release` 工作流
4. Release 里需要有安装包签名文件；把 `latest.json` 挂到该 Release（或由 CI 上传）

本地已生成开发用密钥对：

- 私钥：`keys/snow.key`（勿提交仓库，已在 `.gitignore`）
- 公钥：已写入 `tauri.conf.json` → `plugins.updater.pubkey`

## 存储与内存

- 售后记录 / 知识库 JSON 落盘时自动 **zlib 压缩**（大于约 256 字节才压）
- 列表只加载 **瘦身摘要**（不含完整聊天记录、知识正文）；打开详情/编辑时再按需解压单条
- 图片仍独立存文件目录，列表不预加载全部图片到内存
- 搜索关键字时在 Rust 侧解压匹配，避免把整库聊天记录常驻前端

## 备份 / 迁移

登录后点顶栏「备份」：

- **导出**：可勾选「售后记录 / 知识库 / 资料库」，得到 `.snowpack.zip`
- **导入**：选 zip → 勾选类别 → 合并或清空后导入

换电脑：安装新版 exe → 导入上次备份即可。

## 窗口行为

登录后进入工作台模式：可贴左右边缘、自动收缩成竖条、可置顶；关闭窗口会进托盘，托盘可再打开或退出。

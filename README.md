# 阿布 AI 助手

**安装包镜像由免费开源公益项目 codex-app-mirror (https://codexapp.agentsmirror.com) 提供**

帮助 Windows 和 macOS 用户安装含 Codex 的 ChatGPT 桌面应用。免费、开源、独立开发，与 OpenAI、Microsoft 和镜像维护方无隶属关系。无需注册阿布账号，无广告、捆绑和付费解锁。

## 使用

1. 选择适合电脑的安装助手。Windows x64 使用单文件 EXE，Mac 使用 ZIP 中的 Abu.app。仅使用可信渠道的版本，遇到无法验证发布者等安全提示，请取消并改用[官方渠道](https://chatgpt.com/download/)。
2. 助手检查系统、现有安装与可用版本。核对窗口内的目标版本和下载来源，保存工作，退出正在运行的 ChatGPT，然后点击「一键安装」或「确认更新」。检查阶段不会下载桌面安装包。
3. 安装后打开 ChatGPT，使用自己的账号登录。在侧边栏进入 Codex。请先核对[官方支持地区](https://help.openai.com/en/articles/7947663-chatgpt-supported-countries)和账号权限。下载线路不改变服务的可用地区。

**发布状态**　源码仓库不提供第三方应用的二进制副本。没有正式版时请使用官方渠道，测试构建未经正式发行签名、公证或全部真机验收。

## 安装帮助与隐私

- Windows 需要 64 位 Windows 10（内部版本 17763 起）或 Windows 11，系统自带的 curl、PowerShell 与正常工作的应用安装组件。建议预留 5 GB 空间。缺失系统依赖或策略不允许安装时，请使用[微软商店](https://apps.microsoft.com/detail/9PLM9XGG6VKS)或联系设备管理员。不会关掉系统保护或强制终止应用。
- macOS 助手要求 13.0 或以上。桌面应用最低版本要求按发布清单检查。安装前校验应用标识、版本、架构和签名团队。
- 如遇网络中断，保留窗口并继续下载。关闭后清理未完成的下载。出现文件校验错误时停止安装，等待版本同步或选择官方渠道。
- 通过 QQ 1284313020、邮件 abu@byabu.org 或 [Issues](https://github.com/jinwandalaohu66/Abu-Installer/issues) 反馈安装问题。免费提供安装帮助，无需加好友即可使用。请只提供系统、出错步骤和错误代码。日志留在本机，请勿发送个人信息、密码、验证码、Cookie、令牌或密钥。
- 公益模式使用真实仓库标识访问公开的 `/latest/` 路由。由上游按网络分流，具体可用性和速度以实际网络为准。若清单线路不可用，尝试公开 GitHub 稳定版清单。下载线路不可用时尝试 OpenAI 原版地址。始终检查预期大小、SHA-256 和系统签名，失败即停止。阿布自身版本检查走 GitHub，不阻塞桌面应用安装。
- 版本检查至少间隔 30 分钟，失败也计入冷却。助手只经 HTTPS 请求版本和文件。网络服务会收到正常联网所需的请求信息，详见[镜像服务条款与隐私说明](https://codexapp.agentsmirror.com/terms/)。不会收集聊天记录，不处理登录凭据，不更改系统代理。
- 两份在线清单均不可用时，可使用构建时最近七天内核对过的摘要和包标识从官方源尝试安装。日志会标明备用状态。仅在重新生成清单后构建的版本才包含这份快照，过期或与实际文件不符时不能使用。

## 从源码构建

需要近期稳定版 Rust（支持 File 锁）、平台编译工具和 Node.js 22 或以上。Windows 请安装 Visual Studio C++ Build Tools 与 Windows SDK，Mac 请安装 Xcode 命令行工具。

```sh
node --test tests/catalog.test.mjs
node tests/upstream.mjs
cargo test --locked
cargo build --locked --release --target x86_64-pc-windows-msvc
node package.mjs x86_64-pc-windows-msvc
```

请在目标系统执行。Mac 将最后两行的目标换为 `aarch64-apple-darwin` 或 `x86_64-apple-darwin`，Windows ARM64 使用 `aarch64-pc-windows-msvc`。文件在 `output/releases`。无环境变量的构建只取 GitHub 公开清单并使用 OpenAI 官方源。自动化见 [.github/workflows/assistant.yml](.github/workflows/assistant.yml)。手动选择 Windows 单平台验证将测试原生窗口启动和退出，不安装 ChatGPT。

本项目公开仓库启用公益模式。二次开发者请先核对[接入条件](https://codexapp.agentsmirror.com/terms/)。仅当完整源码已公开、项目及关联界面完全免费且非商业、保留来源声明时，才可在编译和打包时设置 `ABU_PUBLIC_REPO` 为自己真实的公开 `owner/repo`。禁止冒用他人身份、反代或硬编码底层节点。商业分发请移除托管服务地址并使用独立来源。代码许可不包含镜像带宽。

## 许可与来源

本助手源码使用 [MIT 许可](LICENSE)。vendor/crates 包含 [Wangnov/Codex-App-Manager v0.5.23](https://github.com/Wangnov/Codex-App-Manager/tree/v0.5.23) 的安装引擎源码，原始提交 61094c697f55a7acef5ac0de8d818bfdff3d4218，保留[原始许可](vendor/LICENSE)。第三方软件、商标和图标的权利归相应权利人所有。

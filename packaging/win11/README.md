# SocioSim Win11 原生测试安装包（零 Docker 依赖）

仅面向 Windows 11 测试用户，仅包含 Web 工作台（`sim-web.exe` + 编译后的前端静态资源），**不含源码、设计稿、原生桌面端，也无需 Docker Desktop 或 WSL2**。

## 构建（开发者本机直接运行）

```powershell
# 标准单文件版（内置 tar.xz 极高压缩载荷，编译依赖默认走 npmmirror / rsproxy）
.\packaging\win11\build-installer.ps1

# 复用已编译的 sim-web.exe 与 frontend/dist，仅重新打包
.\packaging\win11\build-installer.ps1 -SkipCompile

# 超薄在线版（exe < 80KB；测试用户安装时自动走国内镜像测速拉取 tar.xz 并校验 SHA-256）
.\packaging\win11\build-installer.ps1 -Thin -PayloadUrl "https://github.com/11451579799/SocioSim/releases/download/v0.4.0/sociosim-payload.tar.xz"
```

产物位于 `packaging/win11/out/`：
- `SocioSim-Setup-<ver>.exe`：Windows 11 原生单文件自解压安装包（系统内置 `csc.exe` 封装，无多余闪黑框，支持透传参数）
- `SocioSim-Setup-<ver>.zip`：备用压缩包（解压后双击 `setup.cmd`）
- `sociosim-payload.tar.xz`：核心载荷（超薄模式上传用）

## 安装（测试用户）

双击 `SocioSim-Setup-<ver>.exe` 即可，在 Windows Terminal 中自动上演科幻部署流程：

| 阶段 | 内容 |
| --- | --- |
| 0x01 系统侦察 | Win11 build、CPU、内存、磁盘、Win11 原生 `tar.exe (liblzma)` |
| 0x02 运行库链路 | 检测 VC++ 2015–2022 (x64)；缺失时才在线探测 CDN/winget 静默安装（不打进安装包） |
| 0x03 载荷解密与解包 | 超薄模式下走国内镜像测速雷达拉取；SHA-256 逐位锁定校验；`tar.exe -xJf` 解包 |
| 0x04 节点注册 | 写入控制台脚本，创建开始菜单/桌面快捷方式，注册「程序与功能」卸载入口 |
| 0x05 点火 | 自动避让占用端口，后台拉起 `sim-web.exe`，链路握手后超空间跃迁并自动打开浏览器 |

可选参数：`-Port 8787`、`-InstallDir <路径>`、`-PayloadUrl <覆盖载荷直链>`、`-VcRedistUrl <自定义 VC++ 镜像>`、`-NoFx`（关闭动画）。

安装后可通过开始菜单/桌面打开工作台，或运行 `%LOCALAPPDATA%\SocioSim\sociosim.cmd [open|start|stop|restart|status|logs|uninstall]` 管理。

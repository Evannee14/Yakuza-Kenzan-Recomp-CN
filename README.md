<p align="center">
  <img src="packaging/linux/kenzan.png" width="160" alt="Kenzan logo">
</p>

<h1 align="center">如龙 见参！PC 移植版 · 中日英三语<br>Yakuza Kenzan Recomp · Chinese / Japanese / English</h1>

《如龙 见参！》（PS3，2008）重编译为原生 PC 程序，游戏时无需模拟器，支持 **中文、日文、英文**。

*Like a Dragon: Kenzan! (PS3, 2008), recompiled into a native PC program, no emulator while you play, in
**Chinese, Japanese or English**.*

本项目是 [IvanBarbosaFilho/Yakuza-Kenzan-Recomp](https://github.com/IvanBarbosaFilho/Yakuza-Kenzan-Recomp)
的分支，在原项目基础上加入中文支持。原项目的完整说明（构建方法、技术细节等）见 [README_UPSTREAM.md](README_UPSTREAM.md)
或原项目页面。

*A fork of [IvanBarbosaFilho/Yakuza-Kenzan-Recomp](https://github.com/IvanBarbosaFilho/Yakuza-Kenzan-Recomp)
that adds Chinese. For the full documentation (building, how it works), see [README_UPSTREAM.md](README_UPSTREAM.md)
or the upstream page.*

> **本程序不含游戏本体。** 需要你自己的游戏光盘镜像。
>
> ***No game data is included.** You need your own copy of the game.*

## 需要准备 · What you need

- 日版 PS3 光盘 **BLJM60064**（v1.00）的解密镜像（`.iso`）或解压后的文件夹<br>
  *The Japanese PS3 disc **BLJM60064** (v1.00), as a decrypted `.iso` or its extracted folder.*
- 中文：**中文汉化补丁 1.8**（1.7 也可使用），请到汉化作者的页面下载：https://www.bilibili.com/video/BV1R4smziEGh<br>
  *Chinese: **Chinese translation patch 1.8** (1.7 also works), from the translator's page (link above).*
- 英文（可选）：英文翻译补丁（majDima 等），从 ModDB 下载：https://www.moddb.com/mods/ry-ga-gotoku-kenzan-english-translation-patch<br>
  *English (optional): the English translation patch by majDima and team, from ModDB (link above).*
- Windows 10/11 64 位，支持 AVX2 的 CPU（Intel 四代 / AMD Ryzen 及以上），支持 Vulkan 的显卡，16 GB 内存，约 25 GB 硬盘空间<br>
  *Windows 10/11 64-bit, a CPU with AVX2 (Intel 4th gen / AMD Ryzen or newer), a Vulkan graphics card, 16 GB RAM,
  about 25 GB free disk space.*

## 安装 · Install

1. 从 [最新发布](../../releases/latest) 下载 `Kenzan-Windows-Chinese.zip`，解压到本地硬盘的文件夹，例如 `D:\Games\Kenzan`（不要放在 *Program Files*）。<br>
   *Download `Kenzan-Windows-Chinese.zip` from the [latest release](../../releases/latest) and unpack it to a
   folder on a local drive (not Program Files).*
2. 运行 `Kenzan Launcher.exe`，打开“安装”页。<br>
   *Start `Kenzan Launcher.exe` and open the **Install** tab.*
3. 选择游戏（`.iso` 或文件夹）和汉化补丁（`.rar`），语言选“中文汉化”，点“安装”。约需几分钟。<br>
   *Pick your game (`.iso` or folder) and the translation patch, choose the language, press **Install**. It takes
   a few minutes.*
4. 点“开始游戏”。<br>
   *Press **Play**.*

程序未经代码签名，Windows 首次运行可能会提示：点“更多信息 → 仍要运行”。

*The programs are not code-signed: if SmartScreen warns, choose More info → Run anyway.*

## 切换语言 · Languages

游戏语言在启动器“主页 → 语言”中切换，即时生效，存档在所有语言下通用。每种翻译只需安装一次，安装在游戏旁边，不会修改游戏文件。
启动器界面的语言用右下角的“中文 / English”按钮切换。

*Switch the game's language on the launcher's Home page; it is instant and saves work in every language. Each
translation is installed once, beside the game, without changing the game's files. The launcher's own language
is the "中文 / English" button at the bottom right.*

## 更新 · Updates

启动器启动时会检查本项目的新版本，询问后再更新。游戏、存档、设置、按键和模组都会保留。

*The launcher checks this fork for new releases at start and asks before updating. Your game, saves, settings,
controls and mods are kept.*

## 按键 · Keys

| 按键 Key | 功能 Action |
|---|---|
| **F1** | 帧数显示 · fps counter |
| **F2** | 移植版设置菜单 · the port's settings menu |
| **F3** | 对比 PS3 原版画面 · compare with the original PS3 look |
| **Alt+Enter** | 全屏 · fullscreen |

存档位置：程序文件夹内的 `work/gamedata/dev_hdd0/home/00000001/savedata`，与 PS3 / RPCS3 存档格式相同，可直接复制。

*Saves are in `work/gamedata/dev_hdd0/home/00000001/savedata` in the port's folder, in the PS3's own format
(RPCS3 saves can be copied in).*

## 已知问题 · Known issues

- 目前仅支持 Windows。<br>
  *Windows only for now.*
- 麻将和乌龟赛跑小游戏内置的文字暂时为英文。<br>
  *The mahjong and turtle-race minigames' built-in text is still in English.*
- 游戏内设置菜单（F2）暂为英文。<br>
  *The in-game settings menu (F2) is in English.*

遇到问题请 [提交 issue](../../issues)，并附上日志 `work/logs/last_run_err.txt`（启动器“日志”页可查看）。

*Please [open an issue](../../issues) with the log `work/logs/last_run_err.txt` (shown on the launcher's Log tab).*

## 鸣谢 · Credits

- **中文汉化 · Chinese translation**（补丁 1.7 / 1.8 · patches 1.7 and 1.8）：**[\_\_\_不能说的秘密\_\_\_](https://space.bilibili.com/479464750)**
  （[汉化项目页面 · project page](https://www.bilibili.com/video/BV1R4smziEGh)）。经作者授权使用 · used with the
  translator's permission.
- **原移植项目 · The original port**：[IvanBarbosaFilho/Yakuza-Kenzan-Recomp](https://github.com/IvanBarbosaFilho/Yakuza-Kenzan-Recomp)
  及其贡献者 · and its contributors.
- **英文翻译 · English translation**：majDima, Arcodeaus, jurxd, PauseForTheCat, TheEdgyNerd 等 · and contributors.
- **Pakundo**：60 / 120 FPS 补丁和作弊功能 · the frame-rate patches and gameplay cheats.
- [ps3recomp](https://github.com/sp00nznet/ps3recomp)、[inFAMOUS 2 PC port](https://github.com/SamiEnazi/infamous2-port)
  及其他（完整名单见 [README_UPSTREAM.md](README_UPSTREAM.md#credits)）· and others (full list in README_UPSTREAM.md).

## 许可与声明 · License and legal

代码采用 [MIT 许可](LICENSE)。本项目为粉丝作品，供拥有正版游戏的玩家使用，与 SEGA 及索尼无关。仓库中不含任何游戏数据、固件或密钥，请勿分享游戏文件。
*Ryu ga Gotoku* / *Like a Dragon* 是 SEGA 的商标。

*The code is under the [MIT License](LICENSE). A fan project for people who own the game, not affiliated with or
endorsed by SEGA or Sony. This repository contains no game data, firmware or keys; do not share the game's
files. Ryu ga Gotoku / Like a Dragon is a trademark of SEGA.*

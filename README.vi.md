<div align="center">
  <img src="assets/app-icon.svg" width="88" height="88" alt="Agent Skill Palette icon" />
  <h1>Agent Skill Palette</h1>
  <p><strong>Bảng chọn lệnh di động siêu nhanh trên Windows để tìm, cấu hình cờ <code>--mode</code> và chèn skill (<code>SKILL.md</code>) cho AI Agent</strong></p>
  <p>
    <a href="README.md">English</a> · <strong>Tiếng Việt</strong>
  </p>
  <p>
    <a href="https://github.com/LeLong0606/agent-skill-palette/releases/latest"><img src="https://img.shields.io/github/v/release/LeLong0606/agent-skill-palette?style=flat-square&color=3B82F6" alt="Latest Release" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0EA5E9?style=flat-square" alt="Platform Windows 10/11" />
    <img src="https://img.shields.io/badge/rust-2024%20%2B%20gpui--kit-F97316?style=flat-square" alt="Rust 2024 + gpui-kit" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-PolyForm%20Noncommercial%201.0.0-10B981?style=flat-square" alt="License PolyForm Noncommercial 1.0.0" /></a>
  </p>
</div>

> Tác giả: **Lê Long** ([@LeLong0606](https://github.com/LeLong0606)) · Giấy phép: **[PolyForm Noncommercial 1.0.0](LICENSE)**

---

## Video & Demo Trực Quan (Walkthrough)

<div align="center">
  <img src="assets/demo-walkthrough.gif" width="800" alt="Video demo thao tác thực tế Agent Skill Palette: Alt+M tìm fuzzy, chọn mode/checkbox/enum, đặt con trỏ thông minh, Light theme, Codex $ và Action Panel" />
  <p><em>Luồng thao tác hoàn chỉnh: nhấn <code>Alt+M</code> → tìm fuzzy → chọn mode Radio / Checkbox / <code>←/→</code> enum → tự dán lệnh kèm đặt con trỏ giữa skill &amp; flags · <a href="https://github.com/LeLong0606/agent-skill-palette/releases/tag/v0.3.1">Xem video WebM nét cao (1280×760) tại Releases</a></em></p>
</div>

---

## Tại sao nên dùng Agent Skill Palette?

Khi dùng nhiều AI coding agent (**Claude Code**, **OpenAI Codex CLI**, **Antigravity**, **Cursor**, **VS Code**), số lượng skill `SKILL.md` dễ tăng lên hàng chục hoặc hàng trăm lệnh, mỗi skill lại có `--mode`, `--flag`, tùy chọn enum hoặc tiền tố khác nhau (`/` hay `$`).

| Khi chưa dùng tool | Khi dùng Agent Skill Palette (`Alt+M`) |
|---|---|
| Phải nhớ chính xác tên `/skill`, `$skill` và hàng loạt `--flag` | Bấm **`Alt+M`** ngay trong editor/terminal — tìm kiếm & xem chi tiết trong **&lt; 16–30 ms** |
| Phải mở file `SKILL.md` đọc lại xem mode nào được phép dùng chung | **Dual-Pane Live Preview** hiển thị mô tả đầy đủ, `argument-hint`, nút Radio chống xung đột và chip cờ |
| Dán lệnh xong phải bấm mũi tên trái nhiều lần để gõ prompt vào giữa | **Đặt con trỏ thông minh** tự dán `/skill  --flag` và đưa con trỏ vào đúng khoảng giữa |
| Ngại tool ngoài sửa nhầm thư mục skill hoặc làm mất ảnh đang copy | **Chỉ đọc 100%** thư mục skill + **Bảo vệ Clipboard RAII** không bao giờ xóa ảnh/file/rich-text của bạn |

---

## Thư viện ảnh giao diện (4 chế độ chính)

> *Ảnh chụp minh họa bằng bộ skill mẫu phổ thông (`/code-review`, `/deploy-service`, `$sql-optimize`) trong môi trường demo sạch.*

<table>
  <tr>
    <td align="center" width="50%">
      <strong>1. Dual-Pane Obsidian Dark (Tìm Fuzzy + Ghim + Live Preview)</strong><br/>
      <img src="assets/screenshot-dark-dual-pane.png" alt="Giao diện Dual-Pane Dark" width="440" />
    </td>
    <td align="center" width="50%">
      <strong>2. Argus Porcelain Light (<code>Ctrl+T</code>) + Giao diện Tiếng Việt (<code>Ctrl+L</code>)</strong><br/>
      <img src="assets/screenshot-light-theme.png" alt="Giao diện Light Tiếng Việt" width="440" />
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <strong>3. Màn chọn Flags: Radio + Checkbox + Enum <code>←/→</code> + Con trỏ thông minh</strong><br/>
      <img src="assets/screenshot-flags-enum.png" alt="Giao diện chọn Flags và Enum" width="440" />
    </td>
    <td align="center" width="50%">
      <strong>4. Chế độ Codex <code>$</code> (<code>Ctrl+/</code>) + Quick Action Panel (<code>Ctrl+K</code>)</strong><br/>
      <img src="assets/screenshot-action-panel-codex.png" alt="Quick Action Panel và tiền tố Codex" width="440" />
    </td>
  </tr>
</table>

---

## 1. Dùng nhanh trong 30 giây

1. Tải duy nhất file **`agent-skill-palette.exe`** tại **[Latest Release](https://github.com/LeLong0606/agent-skill-palette/releases/latest)** và đặt vào thư mục riêng (ví dụ `D:\Tools\agent-skill-palette\`).
2. **Double-click** `agent-skill-palette.exe` để chạy nền dưới System Tray *(nếu Windows SmartScreen cảnh báo file chưa ký số: bấm **More info → Run anyway**)*.
3. Chuột phải icon trên **System Tray** để bật **`Khởi động cùng Windows`** (`HKCU\...\Run`, không cần quyền Admin), tải lại danh sách skill, hoặc mở `config.json`.
4. Mở **Orca**, **Windows Terminal**, **VS Code**, hoặc **Cursor**, nhấn **`Alt+M`**, chọn skill/mode rồi nhấn **`Enter`** để chèn thẳng vào ô chat/terminal.

---

## 2. Điểm nổi bật & Kiến trúc bên dưới

- **Bật tức thì với cửa sổ GPU Pre-Warmed (`< 16–30 ms`):** Giữ sẵn 1 cửa sổ `gpui-kit` ẩn (`SW_HIDE` + `DWMWA_TRANSITIONS_FORCEDISABLED`), tự căn giữa đa màn hình & đa DPI bằng `AdjustWindowRectExForDpi` 2 bước, và tự ẩn gọn khi click ra ngoài (`WA_INACTIVE`).
- **Hot-Path 0 đọc đĩa & Watcher nền `ReadDirectoryChangesW`:** Toàn bộ danh sách skill, `config.json`, `state.json`, `vi-map.json` được cache theo `(mtime, len)` trong RAM; luồng Win32 watcher nền (0% CPU khi nghỉ) tự động đồng bộ ngay khi bạn sửa `SKILL.md` hay `config.json`.
- **Giao diện 165Hz+ Dual-Pane + Tìm kiếm Fuzzy & Ghim (`Ctrl+P`):** Chấm điểm theo ranh giới từ (ASCII fast-path & Unicode tiếng Việt), xếp hạng theo thói quen sử dụng (`state.json`), lọc `@agent` (`@claude`, `@codex`, `@project`), và hỗ trợ `aliases`.
- **Đọc chuẩn `SKILL.md` 2026 & Tự nhận diện Dự án:** Hỗ trợ YAML đa dòng (`>` / `|`), `user-invocable: false`, `allowed-tools`, `argument-hint`, gắn nhãn nguồn (`Project`, `Claude`, `Codex`, `Antigravity`), và quét skill cục bộ trong dự án qua `workspace_roots`.
- **Chống chọn sai cờ & Đặt con trỏ thông minh:**
  - **Radio Mode** (`[--strict|--quick]`): chọn mode mới tự bỏ mode xung đột.
  - **Checkbox bổ trợ** (`[--security]`): bật/tắt nhiều cờ bằng `Space`.
  - **Xoay giá trị Enum trực tiếp** (`[--format json|yaml|md]`): bấm `←` / `→` (hoặc `Ctrl+←/→`) ngay trên dòng để đổi giá trị.
  - **Đặt con trỏ thông minh:** chèn `/code-review  --strict --security` rồi tự lùi `VK_LEFT` để con trỏ nằm đúng sau `/code-review ` cho bạn gõ yêu cầu ngay.
- **An toàn tuyệt đối:**
  - **Chỉ đọc 100%:** Không sửa bất kỳ file nào trong thư mục skill; chặn symlink, đường dẫn mạng UNC (`\\...` / `//...`) và file quá khổ (`> 512 KB`).
  - **Bảo vệ Clipboard bằng RAII Guard:** Giữ nguyên ảnh, file (`CF_HDROP`), rich-text, và không bao giờ xóa trắng clipboard nếu đang bị app khác khóa (tự chuyển sang gõ Unicode trực tiếp).
  - **Kiểm tra cửa sổ đích trước khi dán:** Xác minh `IsWindow` + `GetForegroundWindow()` đúng với cửa sổ gốc trước khi gửi `Ctrl+V`; nếu app đang chạy quyền Admin (UIPI), tự chuyển an toàn sang copy clipboard.

---

## 3. Cách viết `SKILL.md` để tool tự nhận `--mode`

Bạn không cần cấu hình thêm gì—chỉ cần khai báo frontmatter chuẩn trong `SKILL.md`:

```markdown
---
name: code-review
description: Review staged diffs for correctness, races, and security issues.
category: workflow
argument-hint: "[--strict|--quick] [--security] [--format json|yaml|md]"
allowed-tools: [Read, Grep, Git]
---
```

- `[--strict|--quick]` → tự nhận thành nhóm **Radio** (`MODE CHÍNH · Chọn 1`).
- `[--security]` → tự nhận thành **Checkbox** (`TÙY CHỌN BỔ TRỢ · Space chọn nhiều`).
- `[--format json|yaml|md]` → tự hiện pill **Enum** `◀ json ▶` xoay nhanh bằng `←` / `→`.

---

## 4. Phím tắt (100% dùng bàn phím)

| Phím | Chức năng |
|---|---|
| `Alt+M` | Mở Skill Palette khi đang đứng ở ứng dụng mục tiêu |
| Gõ chữ | Tìm fuzzy theo tên skill, `@agent` (`@claude`, `@codex`, `@project`), `aliases`, mô tả hoặc `--flag` |
| `Ctrl+K` | Mở Quick Action Panel (Chèn, Chèn nhanh, Chỉ Copy, Mở `SKILL.md`, Mở Explorer, Ghim) |
| `Ctrl+P` | Ghim / Bỏ ghim skill lên đầu danh sách |
| `Ctrl+Shift+C` | Copy câu lệnh vào Clipboard (không dán) |
| `Ctrl+O` | Mở đọc trực tiếp file `SKILL.md` |
| `←` / `→` | Xoay giá trị enum (`--format json\|yaml\|md`), hoặc `Ctrl+←/→` khi đang lọc chữ |
| `↑` / `↓` / `PgUp` / `PgDn` / `Ctrl+Home` / `Ctrl+End` | Di chuyển dòng chọn |
| `Tab` / `Shift+Tab` | Chuyển tiến / lùi giữa các tab danh mục |
| `Space` | Tick / bỏ tick cờ (trong màn hình Flags) |
| `Enter` / `Ctrl+Enter` | Vào chọn flags / Chèn thẳng skill bỏ qua flags |
| `Backspace` / `Alt+←` | Quay lại danh sách skill |
| `Ctrl+T` | Chuyển & lưu giao diện (`Linear Obsidian Dark` ↔ `Argus Porcelain Light`) |
| `Ctrl+/` | Chuyển & lưu prefix (`/` Slash ↔ `$` Codex) |
| `Ctrl+L` | Chuyển & lưu ngôn ngữ giao diện (`VI` ↔ `EN`) |
| `Ctrl+,` | Mở nhanh `config.json` và tự ẩn popup |
| `F5` | Tải lại `config.json`, `vi-map.json` và ép quét lại toàn bộ skill |
| `Esc` | Lần 1 xóa ô tìm (nếu có chữ), lần 2 (hoặc khi trống) ẩn popup |

---

## 5. Thứ tự quét & Cấu hình `config.json` đầy đủ

Khi chạy lần đầu, tool tự tạo `config.json` cạnh `.exe` (hoặc ở `%APPDATA%\agent-skill-palette\config.json` nếu thư mục chỉ-đọc), và tách riêng lịch sử ghim/thói quen vào `state.json`.

1. **Thư mục dự án đang mở** (nhận diện từ tiêu đề cửa sổ hoặc `workspace_roots`, bỏ qua `%USERPROFILE%`):
   - `<project>\.claude\skills`, `<project>\.agents\skills`, `<project>\.codex\skills`
2. `extra_skill_dirs` trong `config.json`
3. `%USERPROFILE%\.gemini\antigravity-cli\skills` và `%USERPROFILE%\.gemini\config\skills`
4. `%USERPROFILE%\.claude\skills`
5. `%USERPROFILE%\.codex\skills` và `%USERPROFILE%\.agents\skills`

```json
{
  "config_version": 2,
  "hotkey": "Alt+M",
  "invoke_prefix": "/",
  "target_processes": [
    "Orca.exe",
    "WindowsTerminal.exe",
    "Code.exe",
    "Cursor.exe"
  ],
  "extra_skill_dirs": [],
  "workspace_roots": [],
  "peek_exclude_processes": [
    "WindowsTerminal.exe",
    "Orca.exe",
    "Code.exe",
    "Cursor.exe",
    "conhost.exe",
    "pwsh.exe",
    "powershell.exe",
    "cmd.exe",
    "alacritty.exe",
    "wezterm-gui.exe"
  ],
  "filter_mode": "all",
  "skill_prefixes": [],
  "language": "vi",
  "theme": "dark",
  "show_non_invocable": false,
  "track_frecency": true,
  "include": [],
  "exclude": [],
  "aliases": {},
  "auto_peek_line": false,
  "cursor_between_skill_and_flags": true,
  "paste_delay_ms": 40,
  "codex_auto_tab": false,
  "codex_char_delay_ms": 18,
  "codex_tab_delay_ms": 120
}
```

- **Đổi phím tắt:** Sửa `"hotkey"` (ví dụ `"Alt+Shift+M"` hoặc `"Ctrl+Alt+M"`).
- **Cảnh báo `auto_peek_line` & Codex/Terminal (`Ctrl+C` / `SIGINT`):** Mặc định tắt (`false`) để mở tức thì và tránh gửi `Ctrl+C` làm thoát session các CLI TUI như Codex CLI; các file `config.json` cũ từ `v0.1`/`v0.2` tự động migrate lên `config_version: 2`, và các terminal host phổ biến trong `peek_exclude_processes` luôn được bỏ qua ngay cả khi tự bật `auto_peek_line: true`.
- **Lệnh tắt (`aliases`):** Ví dụ `{"ship": "/git-release --dry-run"}` để gọi nhanh câu lệnh hay dùng.
- **Đo độ trễ (`--perf-log` / `PALETTE_PERF_LOG=1`):** Xuất file CSV `t0..t6` thuần số vào `%LOCALAPPDATA%\agent-skill-palette\perf\` khi thoát app.
- **Việt hóa tùy chỉnh (`vi-map.json`):** Đặt thêm file `vi-map.json` cạnh `config.json` với khóa `skills`, `flags`, `skill_flags`, `categories` để bổ sung mô tả tiếng Việt riêng mà không đụng tới `SKILL.md` gốc.

---

## 6. Câu hỏi thường gặp (FAQ)

- **Windows SmartScreen báo cảnh báo file chưa ký?** Bấm **More info → Run anyway** hoặc tự build từ source bằng Cargo.
- **Nhấn `Alt+M` không thấy hiện?** Kiểm tra tên file `.exe` của app bạn đang dùng đã nằm trong `"target_processes"` của `config.json` chưa, hoặc rê chuột lên icon System Tray để xem phím tắt có bị phần mềm khác chiếm không.
- **Dán vào cửa sổ chạy quyền Admin chỉ thấy copy chứ không tự paste?** Cơ chế bảo mật UIPI của Windows chặn tiến trình thường gửi phím vào tiến trình Admin; tool tự động bảo toàn bằng cách copy vào Clipboard — bạn chỉ cần bấm `Ctrl+V`.

---

## 7. Tự build từ mã nguồn & Giấy phép

Yêu cầu Windows 10/11 (`x86_64`), **Rust `>= 1.101.0`** (`x86_64-pc-windows-msvc`) + Visual Studio C++ Build Tools:

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

Sản phẩm tuân theo giấy phép **[PolyForm Noncommercial License 1.0.0](LICENSE)**: miễn phí cho cá nhân, học tập và sử dụng phi thương mại; **nghiêm cấm** mang đi bán hoặc thương mại hóa dưới mọi hình thức nếu chưa có văn bản cho phép từ tác giả **Lê Long** ([@LeLong0606](https://github.com/LeLong0606)).

<div align="center">
  <img src="assets/app-icon.svg" width="88" height="88" alt="Agent Skill Palette icon" />
  <h1>Agent Skill Palette</h1>
  <p><strong>Bảng chọn lệnh di động đọc các skill (<code>SKILL.md</code>) đã cài cho AI Agent trên Windows</strong></p>
  <p>
    <a href="README.md">English</a> · <strong>Tiếng Việt</strong>
  </p>
</div>

---

> Tác giả: **Lê Long** ([@LeLong0606](https://github.com/LeLong0606)) · Giấy phép: **[PolyForm Noncommercial 1.0.0](LICENSE)**

Công cụ Windows portable **1 file `.exe` duy nhất** (giao diện GPU `gpui-kit` Dual-Pane + System Tray, hỗ trợ cả **Linear Obsidian Dark** & **Argus Porcelain Light** qua `Ctrl+T` với bo góc Windows 11 DWM), tự động đọc các skill (`SKILL.md`) đã cài sẵn trên máy cho AI coding agent (**Antigravity**, **Claude Code**, **Codex**, **Cursor** hoặc thư mục tùy chọn), giúp bạn mở lên xem mô tả đầy đủ, chọn cờ `--mode` / `--flag` (nếu skill có định nghĩa) và chèn nhanh vào trình soạn thảo hoặc terminal mà không chỉnh sửa bất kỳ file gốc nào.

---

## Giao diện trực quan (Dark & Light)

<table>
  <tr>
    <td align="center">
      <strong>Linear Obsidian Dark</strong><br/>
      <img src="assets/ui-preview-dark.svg" alt="Giao diện Dark Agent Skill Palette" width="440" />
    </td>
    <td align="center">
      <strong>Argus Porcelain Light (<code>Ctrl+T</code>)</strong><br/>
      <img src="assets/ui-preview-light.svg" alt="Giao diện Light Agent Skill Palette" width="440" />
    </td>
  </tr>
</table>

---

## 1. Dùng nhanh trong 30 giây

1. Tải duy nhất file **`agent-skill-palette.exe`** từ [GitHub Releases](https://github.com/LeLong0606/agent-skill-palette/releases/latest) và đặt vào một thư mục riêng (ví dụ `D:\Tools\agent-skill-palette\`).
2. **Double-click** `agent-skill-palette.exe` để chạy nền *(nếu Windows SmartScreen hiện cảnh báo vì file chưa ký số: bấm **More info → Run anyway**)*.
3. Nhìn góc phải thanh Taskbar (**System Tray**) sẽ thấy icon ứng dụng:
   - Chuột phải → tick **`Khởi động cùng Windows`** nếu muốn tự bật mỗi lần mở máy *(lưu vào `HKCU\...\Run`, không cần quyền Admin)*.
4. Mở **Orca**, **Windows Terminal**, **VS Code**, hoặc **Cursor**, nhấn **`Alt+M`** để bật bảng chọn skill (nếu dòng đang gõ đã có `/ten-skill ` hoặc `$ten-skill `, popup mở thẳng danh sách cờ của skill đó).

---

## 2. Điều khiển trong bảng chọn

- **Quét tất cả skill đã cài (mặc định):** Đọc mọi thư mục chứa `SKILL.md`, không phụ thuộc tiền tố tên skill.
- **Chống chọn sai cờ (nếu skill có flags):**
  - Nhóm **`MODE CHÍNH`** hoạt động kiểu **Radio** — chọn cái mới tự bỏ cái cũ.
  - Nhóm **`TÙY CHỌN BỔ TRỢ`** cho phép tick nhiều cờ cùng lúc bằng `Space`.
  - Skill không có flag sẽ chèn thẳng `/ten-skill ` khi bấm `Enter`.
- **Phím tắt (100% không cần chuột):**
  - Gõ chữ: lọc nhanh theo tên skill, mô tả, hoặc cờ `--flag`.
  - `↑` / `↓` / `PgUp` / `PgDn` / `Ctrl+Home` / `Ctrl+End`: di chuyển dòng chọn.
  - `Tab` / `Shift+Tab`: chuyển tiến / lùi giữa các nhóm danh mục skill.
  - `Space`: chọn / bỏ chọn cờ (ở màn Flags).
  - `Enter` / `Ctrl+Enter`: mở danh sách cờ / chèn thẳng skill bỏ qua màn flags.
  - `Backspace` (khi ô tìm trống) / `Alt+←`: quay lại danh sách skill.
  - `Ctrl+T`: chuyển & lưu giao diện (`Dark` ↔ `Light`).
  - `Ctrl+/`: chuyển & lưu prefix (`/ Slash` ↔ `$ Codex`).
  - `Ctrl+L`: chuyển & lưu ngôn ngữ (`VI` ↔ `EN`).
  - `Ctrl+,`: mở nhanh file `config.json`.
  - `F5`: quét lại danh sách skill ngay lập tức.
  - `Esc`: lần 1 xóa ô tìm kiếm (nếu đang có chữ), lần 2 (hoặc khi ô trống) ẩn popup.

---

## 3. Tự động quét đa Agent (`%USERPROFILE%`)

Khi chạy lần đầu, tool tự tạo `config.json` cạnh `.exe` (hoặc tại `%APPDATA%\agent-skill-palette\config.json` nếu thư mục `.exe` chỉ-đọc) và quét theo thứ tự ưu tiên:

1. `extra_skill_dirs` trong `config.json`
2. `%USERPROFILE%\.gemini\antigravity-cli\skills` và `%USERPROFILE%\.gemini\config\skills`
3. `%USERPROFILE%\.claude\skills`
4. `%USERPROFILE%\.codex\skills` và `%USERPROFILE%\.agents\skills`

*(Nếu cài trùng skill ở nhiều nơi, tool tự chống trùng theo tên skill.)*

---

## 4. Tùy biến & Tự build từ mã nguồn

- **Đổi phím tắt:** Sửa `"hotkey": "Alt+Shift+M"` (hoặc `"Ctrl+Alt+M"`) trong `config.json` rồi khởi động lại.
- **Danh sách app hỗ trợ:** Mặc định gồm `["Orca.exe", "WindowsTerminal.exe", "Code.exe", "Cursor.exe"]` — có thể thêm/bớt tùy ý trong `config.json`.
- **Lọc tiền tố (tùy chọn):** Mặc định `"skill_prefixes": []` để quét toàn bộ; nếu muốn thu hẹp có thể điền danh sách tiền tố riêng.
- **Tự build từ source:** Yêu cầu Rust `>= 1.101.0` + MSVC Build Tools trên Windows, sau đó chạy `cargo test` và `cargo build --release`.

---

## 5. Giấy phép (Chỉ dùng phi thương mại)

Mã nguồn và bản phát hành sử dụng giấy phép quốc tế **[PolyForm Noncommercial License 1.0.0](LICENSE)** (`PolyForm-Noncommercial-1.0.0`):

- **Được phép:** Tải về sử dụng cá nhân, học tập, nghiên cứu, thử nghiệm hoặc chỉnh sửa cho mục đích **phi thương mại** (phải giữ nguyên `LICENSE` và dòng bản quyền tác giả).
- **Không được phép:** Mang đi bán, bán lại, đóng gói vào sản phẩm thương mại, hoặc viết lại/đổi tên để kinh doanh thu lợi khi chưa có giấy phép thương mại bằng văn bản từ tác giả **Lê Long** ([@LeLong0606](https://github.com/LeLong0606)).

---

## 6. Gỡ bỏ sạch sẽ (5 giây)

1. Chuột phải icon trên System Tray → bỏ tick **`Khởi động cùng Windows`** (nếu đã bật) → chọn **`Thoát`**.
2. Xóa file `agent-skill-palette.exe` và `config.json`. Không để lại bất kỳ dấu vết nào trong thư mục skill của bạn.

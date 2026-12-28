//! Non-invasive Vietnamese localization overlay map for categories, skills, and --flags.
//! Never modifies installed agent skills; falls back cleanly to each skill's own SKILL.md text.

use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ExternalViMap {
    categories: HashMap<String, String>,
    skills: HashMap<String, String>,
    flags: HashMap<String, String>,
    skill_flags: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct ViLocaleMap {
    categories: HashMap<String, String>,
    skills: HashMap<String, String>,
    flags: HashMap<String, String>,
    skill_flags: HashMap<String, String>,
}

impl Default for ViLocaleMap {
    fn default() -> Self {
        let categories = HashMap::from([
            ("workflow".into(), "Quy trình".into()),
            ("engineering".into(), "Kỹ thuật".into()),
            ("design".into(), "Thiết kế UI".into()),
            ("reasoning".into(), "Tư duy & Nghiên cứu".into()),
            ("media".into(), "Đa phương tiện".into()),
            ("meta".into(), "Hệ thống".into()),
            ("marketing".into(), "Marketing".into()),
            ("runtime".into(), "Runtime".into()),
            ("custom".into(), "Cá nhân".into()),
        ]);

        let skills = HashMap::from([
            ("ak-advise".into(), "Phỏng vấn làm rõ yêu cầu, xem trước và tư vấn thẳng thắn trước khi code".into()),
            ("ak-agent-browser".into(), "Tự động hóa trình duyệt (snapshot, click, form, test UI)".into()),
            ("ak-agentize".into(), "Biến code/API có sẵn thành CLI hoặc MCP server cho AI agent".into()),
            ("ak-agentkit".into(), "Điều phối AgentKit, phân loại tác vụ và chuỗi skill tự động".into()),
            ("ak-ai-artist".into(), "Tạo mockup, visual thương hiệu và concept art qua Nano Banana".into()),
            ("ak-ai-multimodal".into(), "Phân tích và tạo nội dung ảnh, âm thanh, video, tài liệu".into()),
            ("ak-ask".into(), "Trả lời nhanh câu hỏi kỹ thuật, kiến trúc và so sánh giải pháp".into()),
            ("ak-atoz".into(), "Làm trọn gói từ A–Z: chốt yêu cầu, gom điều kiện và chạy đa phiên".into()),
            ("ak-autoresearch".into(), "Chạy vòng lặp thử nghiệm có giới hạn để tối ưu một mục tiêu đo được".into()),
            ("ak-backend-development".into(), "Phát triển backend Node.js, Python, Go (API, service, DB, auth, test)".into()),
            ("ak-better-auth".into(), "Tích hợp Better Auth (email, OAuth, 2FA/MFA, passkey, RBAC)".into()),
            ("ak-bootstrap".into(), "Khởi tạo nhanh dự án web, mobile, CLI, API hoặc MCP kèm review".into()),
            ("ak-brainstorm".into(), "Khám phá ý tưởng mờ, so sánh phương án khả thi trước khi triển khai".into()),
            ("ak-bro".into(), "Diễn đạt lại câu trả lời vừa rồi ngắn gọn, dễ hiểu, ít thuật ngữ".into()),
            ("ak-chrome-profile".into(), "Điều khiển profile Google Chrome thật qua Chrome DevTools MCP".into()),
            ("ak-code-review".into(), "Review code tìm lỗi logic, hồi quy, bảo mật và thiếu sót kiểm thử".into()),
            ("ak-codex-goal".into(), "Dẫn dắt phiên /goal dài hạn trên Codex tới điểm dừng có kiểm chứng".into()),
            ("ak-coding-level".into(), "Chỉnh cấp độ giải thích & độ phức tạp code theo trình độ người dùng".into()),
            ("ak-context-engineering".into(), "Quản lý ngữ cảnh, ngân sách token, nén hội thoại và chọn model".into()),
            ("ak-cook".into(), "Triển khai tính năng, kế hoạch và sửa lỗi theo quy trình chuẩn".into()),
            ("ak-copywriting".into(), "Viết copy chuyển đổi (headline, email, landing page, CTA, CRO)".into()),
            ("ak-cti-expert".into(), "Phân tích tình báo mối đe dọa & OSINT (domain, rò rỉ, forensics)".into()),
            ("ak-databases".into(), "Thiết kế schema và truy vấn MongoDB / PostgreSQL (index, migration, tối ưu)".into()),
            ("ak-debug".into(), "Gỡ lỗi bằng chứng minh nguyên nhân gốc trước khi sửa".into()),
            ("ak-deep-swe".into(), "Đánh giá benchmark model lập trình trên DeepSWE qua Pier/OpenRouter".into()),
            ("ak-deploy".into(), "Triển khai lên Vercel, Cloudflare, Docker, Railway, Fly, AWS, GCP...".into()),
            ("ak-design".into(), "Thiết kế nhận diện thương hiệu, logo, banner, poster và design token".into()),
            ("ak-devops".into(), "Triển khai hạ tầng Cloudflare, Docker, GCP (Cloud Run, GKE), Kubernetes".into()),
            ("ak-diagram".into(), "Tạo sơ đồ kiến trúc, luồng dữ liệu, sequence, workflow tương tác".into()),
            ("ak-docs".into(), "Tạo, cập nhật và kiểm tra tài liệu dự án (README, CLAUDE.md, AGENTS.md)".into()),
            ("ak-docs-seeker".into(), "Tra cứu tài liệu thư viện/framework qua llms.txt và GitHub repo".into()),
            ("ak-document-skills".into(), "Đọc, tạo và chỉnh sửa Word (docx), PDF, PowerPoint (pptx), Excel (xlsx)".into()),
            ("ak-dogfood".into(), "Tự rà soát lại các skill đã dùng trong phiên để cải tiến quy trình".into()),
            ("ak-enhance-ux-ax".into(), "Đánh giá UX và trải nghiệm cho AI (AX: SEO/GEO, llms.txt) của app/web".into()),
            ("ak-excalidraw".into(), "Vẽ sơ đồ Excalidraw (kiến trúc, data flow) và xuất PNG/SVG".into()),
            ("ak-explain".into(), "Giải thích code, hệ thống, lỗi có dẫn chứng (--eli5 / --html)".into()),
            ("ak-fable-thinking".into(), "Suy luận kiểm chứng đa giả thuyết, tự phản biện và kiểm tra bẫy logic".into()),
            ("ak-find-skills".into(), "Tìm kiếm hoặc cài đặt skill phù hợp từ danh mục hiện có".into()),
            ("ak-fix".into(), "Sửa lỗi code, lỗi test, type/lint, log, UI hoặc CI/CD có kiểm chứng".into()),
            ("ak-flow-feature".into(), "Điều hướng phát triển tính năng qua các skill AgentKit phù hợp".into()),
            ("ak-flow-hotfix".into(), "Điều hướng xử lý hotfix khẩn cấp qua các skill AgentKit".into()),
            ("ak-flow-optimize".into(), "Điều hướng tối ưu hiệu năng/chi phí qua các skill AgentKit".into()),
            ("ak-flow-resume".into(), "Điều hướng tiếp tục tác vụ dang dở qua các skill AgentKit".into()),
            ("ak-flow-route".into(), "Phân luồng yêu cầu tự động tới đúng skill AgentKit".into()),
            ("ak-flow-security".into(), "Điều hướng rà soát & vá bảo mật qua các skill AgentKit".into()),
            ("ak-flow-ui".into(), "Điều hướng thiết kế & kiểm tra UI/UX qua các skill AgentKit".into()),
            ("ak-folder-context".into(), "Tạo file CLAUDE.md và AGENTS.md gọn cho quy ước riêng từng thư mục".into()),
            ("ak-frontend-design".into(), "Thiết kế & code giao diện frontend sắc nét từ brief, ảnh hoặc video".into()),
            ("ak-frontend-development".into(), "Phát triển frontend React/TypeScript (Suspense, TanStack Router, MUI)".into()),
            ("ak-git".into(), "Stage, commit, push, merge Git theo conventional commits & quét secret".into()),
            ("ak-github".into(), "Thao tác GitHub qua gh CLI (issue, PR, review, Actions CI/CD, repo)".into()),
            ("ak-gkg".into(), "Điều hướng mã nguồn theo ngữ nghĩa với GitLab Knowledge Graph".into()),
            ("ak-goal-warmup".into(), "Chuẩn bị hợp đồng mục tiêu & tiền kiểm trước khi chạy phiên /goal dài".into()),
            ("ak-google-adk-python".into(), "Xây dựng AI agent với Google ADK Python (multi-agent, A2A, MCP)".into()),
            ("ak-graphify".into(), "Xây dựng đồ thị tri thức truy vấn được từ code, tài liệu và ảnh".into()),
            ("ak-handoff".into(), "Viết bản bàn giao Markdown sạch ngữ cảnh cho một coding agent mới".into()),
            ("ak-help".into(), "Mở trợ giúp AgentKit về các skill, lệnh và quy trình".into()),
            ("ak-hyperframes".into(), "Render video ngắn, clip ra mắt từ HTML bằng HeyGen HyperFrames CLI".into()),
            ("ak-interview-docs".into(), "Phỏng vấn để biến tầm nhìn thành tài liệu (README, ADR, chiến lược)".into()),
            ("ak-issue-to-plan".into(), "Biến GitHub issue thành kế hoạch đã brainstorm, validate và red-team".into()),
            ("ak-journal".into(), "Ghi nhật ký kỹ thuật theo dòng thời gian cho phiên làm việc".into()),
            ("ak-llms".into(), "Sinh llms.txt, llms-full.txt và bản .md cho từng trang theo chuẩn llmstxt.org".into()),
            ("ak-loop".into(), "Chạy lặp N vòng tự động tối ưu theo chỉ số cơ học và giữ/bỏ thay đổi".into()),
            ("ak-markdown-novel-viewer".into(), "Đọc file Markdown trong giao diện sách gọn nhẹ qua HTTP".into()),
            ("ak-mcp-builder".into(), "Xây dựng, nâng cấp, test và phát hành MCP server (TS SDK / Python)".into()),
            ("ak-media-processing".into(), "Xử lý media với FFmpeg (video/audio), ImageMagick (ảnh) và tách nền AI".into()),
            ("ak-mermaidjs-v11".into(), "Vẽ biểu đồ Mermaid.js v11 (flowchart, sequence, ER, Gantt, state...)".into()),
            ("ak-mintlify".into(), "Xây dựng & bảo trì trang tài liệu Mintlify (docs.json, MDX, OpenAPI)".into()),
            ("ak-mobile-development".into(), "Phát triển app iOS/Android bằng React Native, Flutter, SwiftUI, Compose".into()),
            ("ak-orchestrate".into(), "Điều phối job đa bước hoặc song song giữa các phiên runtime có worktree".into()),
            ("ak-page-builder".into(), "Xây dựng trình tạo trang kéo-thả widget, preview và xuất bản".into()),
            ("ak-payment-integration".into(), "Tích hợp thanh toán SePay/PayFS (VietQR), Stripe, Polar, PayPal, Paddle...".into()),
            ("ak-plan".into(), "Lập kế hoạch triển khai theo từng phase kèm tiêu chí nghiệm thu".into()),
            ("ak-plans-kanban".into(), "Mở bảng Kanban quản lý kế hoạch AgentKit trên giao diện CLI".into()),
            ("ak-predict".into(), "Cho 5 chuyên gia tranh luận trước để bắt sớm lỗi kiến trúc, bảo mật, UX".into()),
            ("ak-preview".into(), "Xem file hoặc tạo trang trình bày, slide, sơ đồ giải thích trực quan".into()),
            ("ak-problem-solving".into(), "Áp dụng kỹ thuật giải quyết bế tắc hệ thống, đơn giản hóa hoặc mở rộng".into()),
            ("ak-project-management".into(), "Theo dõi tiến độ, trạng thái plan và giữ liên tục giữa các phiên".into()),
            ("ak-project-organization".into(), "Sắp xếp lại cấu trúc thư mục, file và tài nguyên trong dự án".into()),
            ("ak-react-best-practices".into(), "Áp dụng mẫu tối ưu hiệu năng React & Next.js chuẩn Vercel".into()),
            ("ak-remotion".into(), "Tạo video lập trình bằng Remotion trong React với animation từ dữ liệu".into()),
            ("ak-repomix".into(), "Đóng gói cả repo thành XML/Markdown/text tối ưu cho AI đọc".into()),
            ("ak-research".into(), "Nghiên cứu giải pháp kỹ thuật, kiến trúc và tổng hợp nguồn uy tín".into()),
            ("ak-research-prompt".into(), "Soạn bản mô tả nghiên cứu đầy đủ ngữ cảnh và tiêu chí đầu ra".into()),
            ("ak-retro".into(), "Tổng kết sprint dựa trên dữ liệu lịch sử Git thực tế".into()),
            ("ak-review-pr".into(), "Review GitHub PR về logic, hồi quy và bảo mật (hỗ trợ fix/merge)".into()),
            ("ak-scenario".into(), "Sinh kịch bản biên (edge case) và test case qua 12 chiều phân tích".into()),
            ("ak-scout".into(), "Khảo sát nhanh codebase bằng tìm kiếm cục bộ và Explore agent".into()),
            ("ak-security".into(), "Kiểm toán bảo mật code & thư viện (OWASP, lộ secret, CVE, STRIDE)".into()),
            ("ak-shader".into(), "Viết GLSL fragment shader (SDF, noise, fBm, màu sắc, chuyển động)".into()),
            ("ak-ship".into(), "Đưa nhánh hoàn thiện ra production: test, review, commit, push, tạo PR".into()),
            ("ak-shopify".into(), "Phát triển Shopify app, extension và theme (GraphQL/REST, Polaris, Liquid)".into()),
            ("ak-show-off".into(), "Tạo trang HTML độc lập đẹp mắt để trình diễn sản phẩm vừa làm".into()),
            ("ak-skill-creator".into(), "Tạo, cập nhật, kiểm định, đóng gói skill và chuẩn đoán routing".into()),
            ("ak-sowat".into(), "Phân tích việc vừa làm theo góc nhìn Product Owner để chọn bước tiếp theo".into()),
            ("ak-stitch".into(), "Sinh thiết kế UI bằng Google Stitch và xuất Tailwind, HTML, DESIGN.md".into()),
            ("ak-sumup".into(), "Tóm tắt toàn bộ phần đã triển khai (quyết định, kiến trúc, cách dùng)".into()),
            ("ak-tanstack".into(), "Xây dựng với TanStack Start, TanStack Form và TanStack AI".into()),
            ("ak-team".into(), "Điều phối nhóm Agent làm việc song song trên nhiều phiên độc lập".into()),
            ("ak-tech-graph".into(), "Vẽ sơ đồ kỹ thuật chuẩn xuất bản (SVG+PNG) theo 7 phong cách trực quan".into()),
            ("ak-test".into(), "Chạy unit, integration, E2E, UI test kèm phân tích coverage & build".into()),
            ("ak-threejs".into(), "Xây dựng trải nghiệm web 3D với Three.js (WebGL/WebGPU, GLTF, vật lý)".into()),
            ("ak-ui-styling".into(), "Thiết kế UI với shadcn/ui (Radix + Tailwind, dark mode, responsive)".into()),
            ("ak-ui-ux-pro-max".into(), "Tư vấn hệ thống thiết kế UI/UX web & mobile (màu, font, UX, a11y)".into()),
            ("ak-vault".into(), "Lưu trữ, tìm và dùng secret/API key an toàn qua ak secrets vault".into()),
            ("ak-vibe".into(), "Chạy trọn pipeline từ worktree → plan → cook/fix → review → ship PR".into()),
            ("ak-watzup".into(), "Báo cáo nhanh tình trạng các nhánh Git, worktree và plan đang dở".into()),
            ("ak-web-frameworks".into(), "Xây dựng Next.js, Turborepo monorepo và tối ưu SEO/GEO (sitemap, llms.txt)".into()),
            ("ak-webmcp".into(), "Xây dựng website tích hợp công cụ WebMCP cho trình duyệt agent".into()),
            ("ak-web-testing".into(), "Kiểm thử web với Playwright, Vitest và k6 (E2E, tải, bảo mật, a11y)".into()),
            ("ak-worktree".into(), "Tạo, kiểm tra và dọn dẹp git worktree cô lập (hỗ trợ monorepo)".into()),
            ("ak-xia".into(), "Trích xuất, so sánh hoặc chuyển thể tính năng từ repo khác vào dự án".into()),
            ("ll-mineru-doc".into(), "Trích xuất PDF lớn/scan/tiếng Việt trên GPU cục bộ qua MinerU & Qwen3-VL".into()),
            ("ll-root-why".into(), "Hỏi chuỗi 'Tại sao?' tới gốc rễ & phản biện phần cứng/Ops trước khi sửa".into()),
            ("ll-rust-vsa-enterprise".into(), "Thiết kế, scaffold và audit backend Rust 2024 kiến trúc 4-Crate Hexagonal/VSA".into()),
        ]);

        let flags = HashMap::from([
            ("--auto".into(), "Tự động chọn chế độ phù hợp".into()),
            ("--fast".into(), "Bỏ research, xử lý nhanh gọn".into()),
            ("--hard".into(), "Phân tích sâu, red-team & kiểm chứng kỹ".into()),
            ("--deep".into(), "Khảo sát đa pha cho thay đổi lớn".into()),
            ("--parallel".into(), "Chia việc chạy song song nhiều agent".into()),
            ("--two".into(), "So sánh 2 phương án kiến trúc kèm đánh đổi".into()),
            ("--debate".into(), "Tranh luận đa góc nhìn trước khi chốt".into()),
            ("--ultra".into(), "Best-of-5 verifier chọn phương án tối ưu".into()),
            ("--yagni".into(), "Cắt gọn phạm vi thừa, giữ đúng cốt lõi".into()),
            ("--tdd".into(), "Viết test trước khi triển khai (Test-First)".into()),
            ("--html".into(), "Xuất báo cáo HTML tương tác".into()),
            ("--md".into(), "Xuất báo cáo Markdown có cấu trúc".into()),
            ("--wiki".into(), "Xuất bản tài liệu lên AgentWiki".into()),
            ("--github".into(), "Tạo hoặc phản hồi trực tiếp GitHub Issue".into()),
            ("--advice".into(), "Bật giám sát cố vấn qua các mốc kiểm tra".into()),
            ("--interactive".into(), "Tạm dừng để bạn duyệt ở các bước chính".into()),
            ("--no-test".into(), "Bỏ qua chạy test và ghi nhận khoảng trống".into()),
            ("--no-tasks".into(), "Không đồng bộ phase vào danh sách task".into()),
            ("--skip-journal".into(), "Bỏ qua bước ghi nhật ký tự động".into()),
            ("--eli5".into(), "Giải thích cực dễ hiểu bằng ví dụ đời thường".into()),
            ("--ak-render".into(), "Biên dịch HTML bằng AK Render CLI".into()),
            ("--review".into(), "Yêu cầu duyệt thủ công ở từng bước lớn".into()),
            ("--quick".into(), "Sửa nhanh đúng nguyên nhân cục bộ".into()),
            ("--apply".into(), "Áp dụng thay đổi trực tiếp vào file".into()),
            ("--ask".into(), "Hỏi làm rõ từng bước trước khi quyết định".into()),
            ("--mode".into(), "Chọn chế độ thực thi cụ thể".into()),
            ("--report".into(), "Lưu kết quả ra file báo cáo".into()),
            ("--no-antv".into(), "Tắt lớp biểu đồ AntV trong báo cáo".into()),
            ("--no-diagram-design".into(), "Tắt bước thiết kế sơ đồ tự động".into()),
            ("--no-editorial-visuals".into(), "Tắt minh họa editorial trong HTML".into()),
            ("--all".into(), "Quét hoặc kiểm tra toàn bộ phạm vi".into()),
            ("--verbose".into(), "Hiển thị chi tiết đầy đủ".into()),
            ("--agent".into(), "Chỉ định coding agent/runtime thực thi".into()),
            ("--allinone".into(), "Chạy gộp toàn bộ chuỗi xử lý trong một lượt".into()),
            ("--ascii".into(), "Xuất sơ đồ hoặc xem nhanh dạng ASCII text".into()),
            ("--beta".into(), "Phát hành lên nhánh hoặc kênh thử nghiệm beta".into()),
            ("--both".into(), "Thực hiện đồng thời cả hai tùy chọn/đầu ra".into()),
            ("--case".into(), "Tạo hoặc chạy theo hồ sơ điều tra case cụ thể".into()),
            ("--chain".into(), "Chọn chuỗi suy luận (reason hoặc probe)".into()),
            ("--cli".into(), "Xuất dưới dạng công cụ dòng lệnh (CLI)".into()),
            ("--compare".into(), "So sánh đối chiếu giữa hai phiên bản hoặc repo".into()),
            ("--copy".into(), "Sao chép trực tiếp tính năng sang dự án hiện tại".into()),
            ("--cross-runtime".into(), "Cho phép điều phối qua nhiều runtime agent khác nhau".into()),
            ("--cwd".into(), "Thư mục làm việc gốc cho phiên hoặc job con".into()),
            ("--decision-label".into(), "Tên nhãn GitHub dùng cho issue cần chốt quyết định".into()),
            ("--delegate".into(), "Giao việc cho nhóm teammate thực hiện song song".into()),
            ("--deps-only".into(), "Chỉ kiểm tra lỗ hổng trong các thư viện phụ thuộc".into()),
            ("--devs".into(), "Số lượng teammate lập trình viên tham gia nhóm".into()),
            ("--diagram".into(), "Tạo sơ đồ trực quan giải thích luồng/kiến trúc".into()),
            ("--diff".into(), "Hiển thị hoặc tóm tắt phần thay đổi (git diff)".into()),
            ("--dispatch".into(), "Giao bản bàn giao cho agent/runtime khác chạy tiếp".into()),
            ("--domain".into(), "Thu hẹp theo lĩnh vực/domain phân tích cụ thể".into()),
            ("--dry-run".into(), "Chạy thử xem trước kết quả, chưa ghi hay đẩy thật".into()),
            ("--evidence".into(), "Đính kèm ID sự kiện/bằng chứng từ phiên chạy".into()),
            ("--explain".into(), "Tạo bản giải thích trực quan về code hoặc hệ thống".into()),
            ("--export".into(), "Xuất sơ đồ/tài nguyên ra file ảnh PNG hoặc SVG".into()),
            ("--files".into(), "Giới hạn phạm vi file theo mẫu glob".into()),
            ("--fix".into(), "Tự động sửa lỗi hoặc áp dụng bản vá đã kiểm chứng".into()),
            ("--flow".into(), "Chạy theo quy trình điều tra phân tầng tự động".into()),
            ("--focus".into(), "Tập trung phân tích vào một phần/kịch bản cụ thể".into()),
            ("--force".into(), "Cho phép ghi đè nếu file đích đã tồn tại".into()),
            ("--format".into(), "Chọn định dạng tệp xuất ra (svg, html, md...)".into()),
            ("--framework".into(), "Chỉ định framework UI mục tiêu (React, Flutter...)".into()),
            ("--from-audit".into(), "Tạo/cập nhật dựa trên báo cáo audit có sẵn".into()),
            ("--full".into(), "Quét hoặc sinh đầu ra đầy đủ toàn bộ phạm vi".into()),
            ("--handoff".into(), "Dùng lại file bàn giao (handoff) có sẵn thay vì tạo mới".into()),
            ("--improve".into(), "Cải tiến lại tính năng vừa trích xuất cho khớp dự án".into()),
            ("--include-diff".into(), "Đính kèm tóm tắt git diff (giới hạn dung lượng)".into()),
            ("--include-status".into(), "Đính kèm ảnh chụp ngắn trạng thái git status".into()),
            ("--internal".into(), "Chạy chế độ nội bộ (đã cũ, nên dùng mặc định)".into()),
            ("--interview".into(), "Phỏng vấn làm rõ yêu cầu test trước khi chạy".into()),
            ("--iterations".into(), "Số vòng lặp tối đa để thử nghiệm/tối ưu".into()),
            ("--json".into(), "Xuất kết quả dưới dạng JSON có cấu trúc".into()),
            ("--kit".into(), "Chỉ định bộ skill kit mục tiêu để thao tác".into()),
            ("--live".into(), "Kết nối trực tiếp lên canvas MCP đang mở".into()),
            ("--long-horizon".into(), "Tối ưu skill cho tác vụ dài hạn nhiều phiên".into()),
            ("--loop".into(), "Lặp lại vòng kiểm tra-sửa tối đa N lần".into()),
            ("--mcp".into(), "Xuất hoặc chạy qua giao thức MCP server".into()),
            ("--md-links".into(), "Chèn thêm liên kết tới bản .md cho từng trang".into()),
            ("--merge".into(), "Tự động merge sau khi hoàn tất kiểm tra".into()),
            ("--metric".into(), "Chỉ số đo lường dùng để đánh giá tối ưu".into()),
            ("--model".into(), "Ghi đè model AI dùng cho phiên thực thi".into()),
            ("--observe".into(), "Quan sát app/URL đang chạy để rút ra hành vi".into()),
            ("--out".into(), "Đường dẫn file xuất kết quả đầu ra".into()),
            ("--output".into(), "Đường dẫn file đích để lưu kết quả xuất ra".into()),
            ("--pending".into(), "Review các thay đổi đang chờ (staged/unstaged)".into()),
            ("--personal".into(), "Thao tác với bộ skill cá nhân của người dùng".into()),
            ("--plan-ready-label".into(), "Tên nhãn GitHub đánh dấu plan đã sẵn sàng".into()),
            ("--plan-review".into(), "Tạo trang xem trước & duyệt kế hoạch (plan)".into()),
            ("--port".into(), "Chuyển thể (port) tính năng sang kiến trúc dự án này".into()),
            ("--preset".into(), "Chọn bộ giao diện mẫu (classic, blueprint...)".into()),
            ("--profile".into(), "Chỉ định tên profile Chrome để điều khiển".into()),
            ("--project".into(), "Áp dụng trong phạm vi dự án hiện tại".into()),
            ("--provider".into(), "Chọn nhà cung cấp AI backend (google, openrouter...)".into()),
            ("--query".into(), "Truy vấn trực tiếp một thực thể hoặc dấu hiệu cụ thể".into()),
            ("--recap".into(), "Tổng hợp nhanh lại công việc và kết quả trong phiên".into()),
            ("--red-team".into(), "Kích hoạt kiểm thử tấn công giả lập (red-team)".into()),
            ("--reply".into(), "Trả lời trực tiếp các nhận xét review trên PR".into()),
            ("--repo".into(), "Chỉ định repository GitHub mục tiêu (owner/name)".into()),
            ("--researchers".into(), "Số lượng teammate nghiên cứu tham gia nhóm".into()),
            ("--resume".into(), "Tiếp tục chạy lại từ phiên/run-id đã lưu trước đó".into()),
            ("--reviewers".into(), "Số lượng teammate review code tham gia nhóm".into()),
            ("--saturation".into(), "Lặp đến khi kịch bản đạt bão hòa, không còn case mới".into()),
            ("--secrets-only".into(), "Chỉ quét rò rỉ secret/API key trong mã nguồn".into()),
            ("--ship".into(), "Chạy trọn tới bước đóng gói & đẩy PR phát hành".into()),
            ("--since".into(), "Giới hạn mốc thời gian bắt đầu (YYYY-MM-DD)".into()),
            ("--skill".into(), "Chỉ định tên một skill cụ thể để phân tích".into()),
            ("--skip".into(), "Bỏ qua bước tạo sinh ảnh phụ không cần thiết".into()),
            ("--skip-docs".into(), "Bỏ qua bước kiểm tra/cập nhật tài liệu khi ship".into()),
            ("--skip-review".into(), "Bỏ qua vòng review tự động khi ship".into()),
            ("--skip-risk".into(), "Bỏ qua bước đánh giá rủi ro khi ship".into()),
            ("--skip-tests".into(), "Bỏ qua bước chạy test khi ship".into()),
            ("--slides".into(), "Tạo bộ slide trình bày trực quan từ nội dung".into()),
            ("--social".into(), "Chuẩn bị bài đăng chia sẻ phát hành lên mạng xã hội".into()),
            ("--stepbystep".into(), "Chạy từng bước một, có kiểm tra giữa các chặng".into()),
            ("--stop".into(), "Dừng server preview đang chạy nền".into()),
            ("--style".into(), "Chọn phong cách thiết kế hoặc định dạng đầu ra".into()),
            ("--sweep".into(), "Quét rộng toàn diện nhiều nguồn OSINT cùng lúc".into()),
            ("--tab".into(), "Chọn tab trình duyệt theo tiêu đề hoặc URL".into()),
            ("--task".into(), "Mô tả trọng tâm nhiệm vụ bàn giao".into()),
            ("--team".into(), "Tổng hợp báo cáo sprint theo dữ liệu cả nhóm".into()),
            ("--theme".into(), "Chọn giao diện sáng hoặc tối (light/dark)".into()),
            ("--user".into(), "Áp dụng trong phạm vi cấu hình chung của user".into()),
            ("--watch".into(), "Theo dõi thay đổi file liên tục và tự cập nhật".into()),
            ("--yes".into(), "Tự động đồng ý mọi xác nhận trong job chạy ngầm".into()),
            ("--yes-post".into(), "Xác nhận cho phép đăng bài công khai sau khi ship".into()),
            ("--yes-post-private".into(), "Xác nhận đăng bài ở chế độ riêng tư/nháp".into()),
            ("--yolo".into(), "Chạy nhanh tự động bỏ qua các bước xác nhận trung gian".into()),
        ]);

        let skill_flags = HashMap::from([
            (
                "ak-plan:--auto".into(),
                "Tự chọn độ sâu plan theo độ phức tạp tác vụ".into(),
            ),
            (
                "ak-cook:--auto".into(),
                "Tự chạy hết các phase đã duyệt không hỏi lại".into(),
            ),
            (
                "ak-advise:--agent".into(),
                "Ủy quyền toàn bộ phiên tư vấn cho advisor subagent".into(),
            ),
            (
                "ak-fix:--auto".into(),
                "Tự chẩn đoán, sửa lỗi và chạy kiểm chứng liên hoàn".into(),
            ),
            (
                "ak-handoff:--output".into(),
                "Đường dẫn file bàn giao cụ thể (phải nằm trong thư mục workspace)".into(),
            ),
            (
                "ak-handoff:--agent".into(),
                "Bắt buộc đi kèm --dispatch: chọn runtime coding agent nhận việc".into(),
            ),
            (
                "ak-handoff:--model".into(),
                "Ghi đè model AI cho job chạy CLI-runtime (không dùng cho --agent nội bộ)".into(),
            ),
            (
                "ak-handoff:--yes".into(),
                "Cho phép job được giao thực hiện chỉnh sửa file không cần hỏi lại".into(),
            ),
            (
                "ak-repomix:--style".into(),
                "Định dạng đóng gói repo: xml, markdown, plain hoặc json".into(),
            ),
            (
                "ak-ui-ux-pro-max:--style".into(),
                "Phong cách giao diện cần tư vấn (glassmorphism, fluent, minimal...)".into(),
            ),
            (
                "ak-agentize:--both".into(),
                "Xuất cả công cụ CLI lẫn MCP server cùng lúc".into(),
            ),
            (
                "ak-ship:--both".into(),
                "Phát hành lần lượt kênh beta rồi tới bản stable".into(),
            ),
            (
                "ak-vibe:--both".into(),
                "Đẩy nhánh beta trước rồi phát hành bản stable sau".into(),
            ),
            (
                "ak-bootstrap:--full".into(),
                "Khởi tạo đầy đủ kèm kiểm tra UX/AX và kiểm chứng end-to-end".into(),
            ),
            (
                "ak-llms:--full".into(),
                "Sinh thêm file llms-full.txt gộp toàn bộ nội dung tài liệu".into(),
            ),
            (
                "ak-review-pr:--fix".into(),
                "Cho phép tự sửa các lỗi tìm thấy ngay trong nhánh PR".into(),
            ),
            (
                "ak-security:--fix".into(),
                "Tự động áp dụng bản vá bảo mật cho lỗi đã xác minh".into(),
            ),
            (
                "ak-retro:--compare".into(),
                "So sánh hiệu suất giữa hai kỳ sprint hoặc hai mốc thời gian".into(),
            ),
            (
                "ak-xia:--compare".into(),
                "Đối chiếu khác biệt giữa repo nguồn và dự án hiện tại".into(),
            ),
            (
                "ak-diagram:--format".into(),
                "Định dạng xuất sơ đồ: svg, fragment hoặc html".into(),
            ),
            (
                "ak-review-pr:--merge".into(),
                "Cho phép tự merge PR sau khi vượt qua review & kiểm thử".into(),
            ),
            (
                "ak-ship:--merge".into(),
                "Tự động merge PR sau khi CI/review đạt yêu cầu".into(),
            ),
        ]);

        Self {
            categories,
            skills,
            flags,
            skill_flags,
        }
    }
}

impl ViLocaleMap {
    /// Load built-in map and optionally merge `<config_dir>/vi-map.json` overrides.
    pub fn load(config_path: &Path) -> Self {
        let mut map = Self::default();
        if let Some(dir) = config_path.parent() {
            let override_path = dir.join("vi-map.json");
            if override_path.is_file()
                && let Ok(raw) = fs::read_to_string(&override_path)
                && let Ok(ext) = serde_json::from_str::<ExternalViMap>(&raw)
            {
                map.categories.extend(ext.categories);
                map.skills.extend(ext.skills);
                map.flags.extend(ext.flags);
                map.skill_flags.extend(ext.skill_flags);
            }
        }
        map
    }

    pub fn translate_category(&self, cat: &str) -> String {
        let key = cat.trim().to_ascii_lowercase();
        if let Some(vi) = self.categories.get(&key) {
            return vi.clone();
        }
        if key.is_empty() {
            "Khác".to_string()
        } else {
            cat.to_string()
        }
    }

    /// Translate skill description; falls back cleanly to original SKILL.md English text.
    pub fn skill_description(&self, skill_name: &str, fallback_en: &str, use_vi: bool) -> String {
        if !use_vi {
            return fallback_en.to_string();
        }
        self.skills
            .get(skill_name)
            .cloned()
            .unwrap_or_else(|| fallback_en.to_string())
    }

    /// Translate flag description; falls back cleanly to original SKILL.md English text.
    pub fn flag_description(
        &self,
        skill_name: &str,
        flag: &str,
        fallback_en: &str,
        use_vi: bool,
    ) -> String {
        if !use_vi {
            return fallback_en.to_string();
        }
        let composite = format!("{skill_name}:{flag}");
        if let Some(vi) = self.skill_flags.get(&composite) {
            return vi.clone();
        }
        if let Some(vi) = self.flags.get(flag) {
            return vi.clone();
        }
        fallback_en.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precedence_and_future_flag_fallback() {
        let map = ViLocaleMap::default();
        assert_eq!(
            map.flag_description("ak-plan", "--auto", "Auto-detect", true),
            "Tự chọn độ sâu plan theo độ phức tạp tác vụ"
        );
        assert_eq!(
            map.flag_description("ak-research", "--yagni", "Cut scope", true),
            "Cắt gọn phạm vi thừa, giữ đúng cốt lõi"
        );
        assert_eq!(
            map.flag_description("ak-plan", "--future-mode", "New upstream mode", true),
            "New upstream mode"
        );
        assert_eq!(
            map.flag_description("ak-plan", "--auto", "Auto-detect", false),
            "Auto-detect"
        );
    }

    #[test]
    fn skill_description_translation_and_fallback() {
        let map = ViLocaleMap::default();
        assert_eq!(
            map.skill_description("ak-databases", "Design schemas", true),
            "Thiết kế schema và truy vấn MongoDB / PostgreSQL (index, migration, tối ưu)"
        );
        assert_eq!(
            map.skill_description("ak-databases", "Design schemas", false),
            "Design schemas"
        );
        assert_eq!(
            map.skill_description("ak-brand-new", "Brand new skill", true),
            "Brand new skill"
        );
    }

    #[test]
    fn overlay_skills_have_full_flag_vi_translations() {
        let map = ViLocaleMap::default();
        let mut idx = crate::skill_index::SkillIndex::new(crate::config::AppConfig::default());
        let skills = idx.list_skills();
        assert!(!skills.is_empty(), "expected installed skills on machine");

        let mut missing_flags = Vec::new();
        for sk in &skills {
            if !map.skills.contains_key(&sk.name) {
                continue;
            }
            for f in &sk.flags {
                let composite = format!("{}:{}", sk.name, f.flag);
                if !map.skill_flags.contains_key(&composite) && !map.flags.contains_key(&f.flag) {
                    missing_flags.push(composite);
                }
            }
        }

        assert!(
            missing_flags.is_empty(),
            "Missing VI flag translations for localized skills: {missing_flags:?}"
        );
    }
}

/* Tiny i18n layer. The app is written in Vietnamese, so the Vietnamese text IS the key; English is looked up in EN.
 * tr('Xóa {n} mục', {n: 3}) -> "Delete 3 items" when the language is English, otherwise the Vietnamese text with {n} filled in.
 * The language comes from the page address (?lang=en|vi), set by the main process from Settings > Language. */
(function (root, factory) {
  if (typeof module === 'object' && module.exports) { module.exports = factory(); }
  else {
    root.I18N = factory();
    root.I18N.initFromLocation(root.location);
    root.I18N.applyDom(root.document); // scripts sit at the end of <body>, so the static text is already there
  }
}(typeof self !== 'undefined' ? self : this, function () {
  'use strict';

  const EN = {
    // ---- toolbar, sidebar, table
    'Thêm link (Ctrl+N)': 'Add link (Ctrl+N)', 'Thêm link': 'Add link', 'Tiếp tục': 'Resume', 'Tạm dừng': 'Pause',
    'Dừng tất cả': 'Pause all', 'Xóa (Delete)': 'Delete (Del)', 'Xóa': 'Delete',
    'Xóa các tải bị lỗi (chưa tải thành công) khỏi danh sách': 'Remove failed downloads from the list', 'Xóa lỗi': 'Clear failed',
    'Xóa các tệp đã tải xong khỏi danh sách': 'Remove finished downloads from the list', 'Xóa đã xong': 'Clear finished',
    'Tùy chọn': 'Settings', 'Tìm tệp…': 'Search files…', 'Chưa có tệp nào': 'No files yet', 'Không có tệp phù hợp': 'No matching files',
    'Dán link bằng': 'Paste a link with', ', kéo thả link vào đây, hoặc dùng tiện ích Vexlo trên Firefox để tự bắt video và tệp tải.': ', drag a link here, or use the Vexlo browser extension to capture videos and files automatically.',
    'Dán link bằng <kbd>Ctrl</kbd> + <kbd>V</kbd>, kéo thả link vào đây, hoặc dùng tiện ích Vexlo trên Firefox để tự bắt video và tệp tải.': 'Paste a link with <kbd>Ctrl</kbd> + <kbd>V</kbd>, drag a link here, or use the Vexlo browser extension to capture videos and files automatically.',
    'Thử đổi bộ lọc hoặc từ khóa tìm kiếm.': 'Try another filter or search term.',
    'Chỉ chọn một lần: khi tệp cuối cùng tải xong sẽ hiện đếm ngược 60 giây rồi mới thực hiện': 'Choose once: after the last file finishes, a 60-second countdown appears before the action runs',
    'Khi tải xong hết:': 'When all done:', 'Khi tải xong hết': 'When all downloads finish', 'Không làm gì': 'Do nothing', 'Tắt máy': 'Shut down',
    'Ngủ': 'Sleep', 'Ngủ đông': 'Hibernate', 'Thoát Vexlo': 'Quit Vexlo', 'Trình duyệt': 'Browser',
    'Trạng thái': 'Status', 'Loại tệp': 'File type', 'Tất cả': 'All', 'Đang tải': 'Downloading', 'Chưa xong': 'Unfinished', 'Đã xong': 'Finished',
    'Tên tệp': 'File name', 'Dung lượng': 'Size', 'Tiến độ': 'Progress', 'Còn lại': 'Remaining', 'Tốc độ': 'Speed', 'Thêm lúc': 'Added',
    'Video': 'Video', 'Âm thanh': 'Audio', 'Nén': 'Archives', 'Chương trình': 'Programs', 'Tài liệu': 'Documents', 'Khác': 'Other',
    // ---- add-link dialog
    'Thêm link tải': 'Add download links', 'Link (mỗi dòng một link)': 'Links (one per line)', 'https://… (hỗ trợ tệp thường, .m3u8, .mpd)': 'https://… (regular files, .m3u8, .mpd)',
    'Tên tệp (không bắt buộc)': 'File name (optional)', 'Tự lấy từ máy chủ': 'Taken from the server', 'Lưu vào': 'Save to',
    'Tự phân loại theo loại tệp': 'Sort into folders by file type', 'Chọn…': 'Browse…', 'Số kết nối': 'Connections',
    'Chất lượng (video luồng)': 'Quality (streaming video)', 'Cao nhất': 'Best', 'Tối đa 1080p': 'Up to 1080p', 'Tối đa 720p': 'Up to 720p',
    'Tối đa 480p': 'Up to 480p', 'Tối đa 360p': 'Up to 360p', 'Thấp nhất': 'Lowest', 'Hủy': 'Cancel', 'Tải sau': 'Download later', 'Bắt đầu tải': 'Start download',
    // ---- ask dialog
    'Xóa luôn tệp đã tải trên ổ đĩa': 'Also delete the downloaded files from disk', 'Không thể khôi phục. Bỏ chọn để chỉ xóa khỏi danh sách và giữ lại tệp.': 'This cannot be undone. Untick to only remove from the list and keep the files.',
    'Ghi nhớ lựa chọn này, không hỏi lại': 'Remember this choice, do not ask again', 'Có thể đổi lại trong Tùy chọn › Chung.': 'You can change this in Settings › General.', 'Đồng ý': 'OK',
    // ---- settings
    'Chung': 'General', 'Tải xuống': 'Downloads', 'Lịch tải': 'Schedule',
    'Ngôn ngữ': 'Language', 'Tự động (theo hệ thống)': 'Automatic (follow system)', 'Tiếng Việt': 'Vietnamese', 'English': 'English',
    'Áp dụng sau khi bấm Lưu': 'Applied after you press Save',
    'Thư mục tải mặc định': 'Default download folder', 'Tự phân loại vào thư mục con': 'Sort into sub-folders automatically',
    'Hiện hộp thoại xác nhận khi bắt được link từ trình duyệt': 'Show the confirmation window when a link comes from the browser',
    'Giống IDM: cho phép đổi tên, thư mục, chất lượng trước khi tải': 'Like IDM: lets you change the name, folder and quality before downloading',
    'Khi xóa một mục đã tải xong': 'When deleting a finished item', 'Luôn hỏi tôi (có thể chọn xóa luôn tệp)': 'Always ask me (with an option to delete the file)',
    'Chỉ xóa khỏi danh sách, giữ lại tệp': 'Only remove from the list, keep the file', 'Xóa cả tệp trên ổ đĩa': 'Also delete the file from disk',
    'Mục chưa tải xong thì chỉ xóa dữ liệu tải dở của chính nó.': 'For unfinished items only their partial data is deleted.',
    'Hiện cửa sổ nhỏ theo dõi tiến độ khi bắt đầu tải': 'Show a small progress window when a download starts',
    'Giống IDM: tốc độ, thời gian còn lại, tạm dừng/hủy ngay trên cửa sổ đó': 'Like IDM: speed, time left, pause/cancel right in that window',
    'Cửa sổ tiến độ nổi lên trên các ứng dụng khác lúc bắt đầu tải': 'Progress window pops up above other apps when a download starts',
    'Hiện lên phía trước một lần cho bạn biết, sau đó chuyển sang ứng dụng khác thì nó bị che. Tắt để chạy âm thầm': 'Comes to the front once so you notice it; switch to another app and it is covered. Turn off to run quietly',
    'Khi tải bị lỗi, cửa sổ tiến độ': 'When a download fails, the progress window', 'Hỏi tôi một lần': 'Ask me once', 'Giữ lại hiển thị lỗi': 'Stays and shows the error', 'Tự đóng': 'Closes itself',
    'Thông báo khi tải xong': 'Notify when a download finishes', 'Đóng cửa sổ thì thu nhỏ xuống khay hệ thống': 'Closing the window minimizes to the system tray',
    'Để Vexlo tiếp tục bắt link từ trình duyệt': 'Lets Vexlo keep capturing links from the browser', 'Tự kiểm tra bản cập nhật mới': 'Check for updates automatically',
    'Gợi ý tải khi bạn sao chép một link file': 'Offer to download when you copy a file link', 'Chép link .zip, .mp4, .exe... là Vexlo hiện thông báo, bấm vào để tải. Mặc định tắt': 'Copy a .zip, .mp4, .exe... link and Vexlo shows a notification; click it to download. Off by default',
    'Tính mã SHA-256 (kiểm tra tệp)': 'Compute SHA-256 (verify file)', 'Đang tính mã SHA-256...': 'Computing SHA-256...', 'Không đọc được tệp': 'Could not read the file',
    'Mã đã được chép vào clipboard. Muốn so khớp, hãy sao chép mã gốc của nhà phát hành rồi chọn lại mục này.': 'The hash was copied to the clipboard. To compare, copy the publisher\'s hash first and choose this item again.',
    'Khớp với mã trong clipboard: tệp nguyên vẹn.': 'Matches the hash in the clipboard: the file is intact.', 'KHÔNG khớp với mã trong clipboard: tệp có thể bị lỗi hoặc bị thay đổi.': 'Does NOT match the hash in the clipboard: the file may be corrupt or altered.',
    'Ưu tiên tải trước': 'Download first', 'Cho xuống cuối hàng đợi': 'Move to end of queue',
    'Giới hạn tốc độ riêng trong một khoảng giờ': 'Separate speed limit during certain hours', 'Ví dụ ban ngày chỉ dùng 500 KB/s để còn mạng cho việc khác, ngoài khoảng giờ này thì dùng giới hạn ở trên. Khoảng giờ có thể qua nửa đêm.': 'For example use only 500 KB/s during the day to keep bandwidth for other things; outside these hours the limit above applies. The window can cross midnight.',
    'Từ': 'From', 'Đến': 'To', 'Giới hạn trong khoảng giờ đó (KB/s, 0 = không giới hạn)': 'Limit during those hours (KB/s, 0 = unlimited)',
    'Giới hạn tốc độ tệp này…': 'Limit speed of this file...', 'Giới hạn tốc độ tệp này': 'Limit speed of this file', 'Tốc độ tối đa (KB/s)': 'Maximum speed (KB/s)', 'Bỏ giới hạn': 'Remove limit', 'Áp dụng': 'Apply',
    'Chỉ áp dụng cho tệp đã chọn, đổi được cả khi đang tải. Vẫn nằm trong giới hạn chung của Cài đặt.': 'Applies only to the selected files and can be changed while downloading. The overall limit in Settings still applies.',
    'Giới hạn {v}/s': 'Limit {v}/s', 'Đã giới hạn {v}/s cho tệp đã chọn': 'Limited the selected files to {v}/s', 'Đã bỏ giới hạn cho tệp đã chọn': 'Removed the limit from the selected files',
    'Có gì mới': "What's new", 'Có gì mới trong Vexlo {v}': "What's new in Vexlo {v}", 'Mở trang phát hành': 'Open release page', 'Đã hiểu': 'Got it',
    'Khi chạy cùng Windows, chạy ngầm dưới khay': 'When starting with Windows, run quietly in the tray', 'Vexlo vẫn mở và bắt link từ trình duyệt nhưng không hiện cửa sổ lên màn hình. Mở lại bằng biểu tượng ở khay hệ thống. Tắt mục này nếu muốn cửa sổ hiện lên.': 'Vexlo still starts and captures links from the browser but does not show its window. Open it again from the tray icon. Turn this off if you want the window to appear.',
    'Xuất danh sách tải': 'Export download list', 'Nhập danh sách tải': 'Import download list', 'Đã lưu {n} mục: {f}': 'Saved {n} items: {f}', 'Không đọc được tệp danh sách': 'Could not read the list file',
    'Đã nhập {n} link ({s} link đã có hoặc không hợp lệ bị bỏ qua)': 'Imported {n} links ({s} already in the list or invalid were skipped)', 'Tệp không có link nào hợp lệ': 'The file has no valid links',
    'Quét virus bằng Windows Defender': 'Scan with Windows Defender', 'Đang quét...': 'Scanning...', 'Không quét được (cần Windows Defender trên Windows)': 'Could not scan (needs Windows Defender on Windows)',
    'Không phát hiện mối đe dọa': 'No threats found', 'Windows Defender phát hiện mối đe dọa! Hãy mở Windows Security để xử lý.': 'Windows Defender found a threat! Open Windows Security to deal with it.',
    'Quét virus': 'Virus scan', 'Windows Defender không quét được tệp này': 'Windows Defender could not scan this file',
    'Không tìm thấy Windows Defender trên máy này. Hãy mở thư mục chứa tệp và quét bằng phần mềm diệt virus bạn đang dùng.': 'Windows Defender was not found on this PC. Open the folder and scan the file with the antivirus you use.',
    'Windows Defender đang bị tắt hoặc không phản hồi (mã lỗi {c}). Hãy bật lại Windows Defender, hoặc mở thư mục chứa tệp và quét bằng phần mềm diệt virus bạn đang dùng.': 'Windows Defender is turned off or not responding (error code {c}). Turn it back on, or open the folder and scan the file with the antivirus you use.',
    'Proxy khi tải': 'Proxy for downloads', 'Không dùng proxy': 'No proxy', 'Theo cài đặt của Windows': 'Use the Windows setting', 'Tự nhập địa chỉ': 'Enter an address',
    'Chỉ hỗ trợ proxy HTTP/HTTPS, không hỗ trợ SOCKS. Địa chỉ nội bộ như localhost luôn đi thẳng. Cần bấm Lưu để áp dụng.': 'Only HTTP/HTTPS proxies are supported, not SOCKS. Local addresses such as localhost always go direct. Press Save to apply.',
    'Proxy yêu cầu đăng nhập (407)': 'The proxy requires a login (407)',
    'Thư mục chứa WinRAR hoặc 7-Zip (tùy chọn)': 'Folder with WinRAR or 7-Zip (optional)',
    'Để trống: tự tìm trong Program Files': 'Leave empty: found automatically in Program Files',
    'Chỉ cần khi bạn dùng bản portable hoặc cài ở nơi khác. Thư mục phải chứa UnRAR.exe, WinRAR.exe hoặc 7z.exe.': 'Only needed for a portable copy or an install elsewhere. The folder must contain UnRAR.exe, WinRAR.exe or 7z.exe.',
    '127.0.0.1:8080, http://tên:mật-khẩu@máy-chủ:8080 hoặc socks5://127.0.0.1:1080': '127.0.0.1:8080, http://user:password@host:8080 or socks5://127.0.0.1:1080',
    'Lấy link từ trang': 'Get links from page', 'Lấy danh sách file, ảnh, video từ một trang web để chọn tải hàng loạt': 'List the files, images and videos of a web page and pick what to download',
    'Địa chỉ trang web': 'Web page address', 'Quét': 'Scan',
    'Vexlo đọc trang và liệt kê các file, ảnh, video mà trang đó liên kết tới. Trang cần đăng nhập hoặc tải nội dung bằng JavaScript có thể thiếu mục.': 'Vexlo reads the page and lists the files, images and videos it links to. Pages that need a login or load content with JavaScript may be missing items.',
    'File (không gồm ảnh, trang)': 'Files (no images or pages)', 'Ảnh': 'Images', 'Trang web': 'Web pages', 'Lọc theo tên…': 'Filter by name…', 'Chọn hết': 'Select all', 'Bỏ chọn': 'Select none',
    'Hiển thị {a} / {b} mục': 'Showing {a} / {b} items', '(lọc bớt để thấy hết)': '(filter to see the rest)', 'Tải': 'Download', 'Tải {n} mục': 'Download {n} items',
    'Hãy nhập địa chỉ bắt đầu bằng http:// hoặc https://': 'Enter an address starting with http:// or https://', 'Đang đọc trang…': 'Reading the page…',
    'Trang trả về lỗi HTTP {s}.': 'The page returned HTTP error {s}.', 'Địa chỉ này là một file, không phải trang web. Hãy dùng "Thêm link".': 'This address is a file, not a web page. Use "Add link".',
    'Trang không phản hồi (quá 25 giây).': 'The page did not respond (over 25 seconds).', 'Địa chỉ không hợp lệ.': 'Invalid address.', 'Không đọc được trang. Kiểm tra mạng hoặc địa chỉ.': 'Could not read the page. Check your connection or the address.',
    'Tìm thấy {n} mục trên: {t}': 'Found {n} items on: {t}', 'Trang này không có link nào để tải.': 'This page has no links to download.',
    'Đã thêm {a} mục vào danh sách tải.': 'Added {a} items to the download list.', 'Bỏ qua {s} mục đã có.': 'Skipped {s} already in the list.',
    'Xem trước và giải nén vào…': 'Preview and extract to…', 'File nén này có mật khẩu': 'This archive has a password',
    'Giải nén vào thư mục': 'Extract into folder', 'Tạo thư mục con riêng cho file nén này': 'Create a separate subfolder for this archive',
    'Đang đọc danh sách file…': 'Reading the file list…', 'Nhập mật khẩu rồi bấm "Giải nén" để xem danh sách và giải nén.': 'Enter the password and press "Extract" to see the list and extract.',
    'Không đọc được danh sách file trong file nén này. Bạn vẫn có thể thử giải nén.': 'The file list of this archive could not be read. You can still try to extract it.',
    '{n} thư mục': '{n} folders', 'có mật khẩu': 'password protected', 'File nén trống.': 'The archive is empty.', '… và {n} mục nữa': '… and {n} more',
    'Tạo thư mục con "{n}"': 'Create subfolder "{n}"', 'Sẽ giải nén vào một thư mục con mới': 'Will extract into a new subfolder', 'Giải nén thẳng vào thư mục đã chọn': 'Extract straight into the chosen folder',
    'Thống kê tải': 'Download statistics', 'Xem thống kê tải': 'View download statistics', 'Thống kê': 'Statistics',
    'Dung lượng đã tải theo ngày, theo trang web và theo loại tệp. Chỉ lưu trên máy này.': 'Amount downloaded per day, per web site and per file type. Stored on this computer only.',
    '14 ngày gần đây': 'Last 14 days', 'Trang web tải nhiều nhất': 'Most downloaded sites', 'Theo loại tệp': 'By file type', 'Xóa thống kê': 'Clear statistics',
    'Hôm nay': 'Today', '7 ngày': '7 days', '30 ngày': '30 days', 'Tổng cộng': 'Total', 'Chưa có dữ liệu.': 'No data yet.', 'Tính từ {d}': 'Since {d}', 'Bấm lần nữa để xóa hết': 'Click again to clear everything',
    'Giao diện': 'Appearance', 'Theo hệ thống': 'Follow the system', 'Sáng': 'Light', 'Tối': 'Dark',
    'Chỉ âm thanh (MP3)': 'Audio only (MP3)', 'Tải bằng yt-dlp (chọn chất lượng bên dưới)': 'Downloaded with yt-dlp (pick the quality below)', 'Video trực tuyến': 'Online video',
    'Dán link video YouTube, TikTok, Facebook hoặc Instagram là tải được, Vexlo dùng yt-dlp cho các trang này.': 'Paste a YouTube, TikTok, Facebook or Instagram video link and it downloads; Vexlo uses yt-dlp for these sites.',
    'Video từ YouTube, TikTok, Facebook': 'Videos from YouTube, TikTok, Facebook', 'Cập nhật yt-dlp': 'Update yt-dlp', 'Tải yt-dlp ngay': 'Get yt-dlp now',
    'Vexlo tải yt-dlp (chương trình mã nguồn mở) về máy ở lần đầu bạn tải video từ các trang này. Khi YouTube đổi cách chặn, bấm nút trên để lấy bản mới.': 'Vexlo downloads yt-dlp (an open-source program) the first time you download a video from these sites. When YouTube changes how it blocks, press the button above to get the newest version.',
    'Đăng nhập bằng trình duyệt (cho video riêng tư, giới hạn tuổi, "xác minh không phải robot")': 'Sign in through a browser (for private videos, age limits, "confirm you are not a bot")',
    'Không dùng': 'Do not use', 'Firefox (khuyên dùng)': 'Firefox (recommended)',
    'Vexlo đọc cookie của trình duyệt bạn chọn để yt-dlp tải như chính bạn. Hãy đăng nhập trang đó trong trình duyệt trước. Cookie chỉ dùng trên máy này.': 'Vexlo reads the cookies of the browser you choose so yt-dlp downloads as you. Sign in to the site in that browser first. Cookies are only used on this computer.',
    'Đã cài, phiên bản {v}': 'Installed, version {v}', 'Chưa cài (tự tải ở lần đầu cần dùng)': 'Not installed (fetched automatically the first time it is needed)', 'Đang tải yt-dlp từ GitHub…': 'Downloading yt-dlp from GitHub…',
    'Đã cập nhật, phiên bản {v}': 'Updated, version {v}', 'Không tải được: {e}': 'Could not download: {e}',
    'Trang yêu cầu đăng nhập hoặc xác minh. Hãy chọn "Cookie trình duyệt" (Firefox) trong Tùy chọn > Cập nhật & công cụ rồi thử lại.': 'The site asks you to sign in or verify. Choose a browser (Firefox) under Options > Updates & tools, then try again.',
    'Video riêng tư hoặc cần đăng nhập. Hãy đăng nhập trong Firefox, rồi chọn "Cookie trình duyệt" trong Tùy chọn > Cập nhật & công cụ.': 'Private video or sign-in required. Sign in in Firefox, then choose a browser under Options > Updates & tools.',
    'Không tìm thấy video trong liên kết này.': 'No video was found in this link.', 'Video không còn khả dụng hoặc bị chặn ở khu vực của bạn.': 'The video is no longer available or is blocked in your region.',
    'Trang đang giới hạn lượt truy cập (HTTP 429). Hãy thử lại sau ít phút.': 'The site is limiting requests (HTTP 429). Try again in a few minutes.', 'Thiếu ffmpeg để ghép hình và tiếng.': 'ffmpeg is missing, needed to merge picture and sound.',
    'Ổ đĩa đã đầy.': 'The disk is full.', 'yt-dlp chưa theo kịp thay đổi của trang này. Hãy bấm "Cập nhật yt-dlp" trong Tùy chọn > Cập nhật & công cụ.': 'yt-dlp has not caught up with a change on this site. Press "Update yt-dlp" under Options > Updates & tools.',
    'Mất kết nối mạng (timeout) khi tải video.': 'Network connection lost (timeout) while downloading the video.', 'yt-dlp báo lỗi không rõ nguyên nhân.': 'yt-dlp reported an error of unknown cause.',
    'yt-dlp báo xong nhưng không thấy tệp video.': 'yt-dlp says it finished but the video file is missing.',
    'Đang lấy thông tin video…': 'Getting video details…', 'Chưa lấy được thông tin video': 'Could not get the video details', 'Không xem trước được video này.': 'This video cannot be previewed.', 'Không có ảnh xem trước.': 'No preview picture.',
    'Không đọc được thông tin video.': 'Could not read the video details.',
    'Xem thử phần đã tải': 'Preview the part downloaded', 'Chưa tải đủ để xem thử, hãy chờ thêm một chút.': 'Not enough downloaded to preview yet, wait a little longer.', 'Chưa có dữ liệu để xem thử.': 'There is no data to preview yet.',
    'Không mở được trình phát video trên máy.': 'Could not open a video player on this computer.', 'Không xem thử được video này.': 'This video cannot be previewed.',
    'Tự giải nén file nén sau khi tải xong': 'Extract archives automatically after downloading', '.zip, .7z, .rar, .tar... được giải nén vào một thư mục cùng tên, ngay cạnh file. File nén gốc được giữ lại. Dùng WinRAR hoặc 7-Zip nếu máy có.': '.zip, .7z, .rar, .tar... are extracted into a folder with the same name next to the file. The original archive is kept. Uses WinRAR or 7-Zip if installed.',
    'Giải nén tại đây': 'Extract here', 'Đang giải nén...': 'Extracting...', 'Đã giải nén': 'Extracted', 'Không giải nén được': 'Could not extract',
    'Cập nhật & công cụ': 'Updates & tools', 'Danh sách tải': 'Download list', 'Chẩn đoán lỗi': 'Troubleshooting',
    'Lưu danh sách tải hiện tại ra một tệp, hoặc nạp lại từ tệp đó (hay từ tệp văn bản mỗi dòng một link). Tiện khi cài lại máy.': 'Save the current download list to a file, or load it again from that file (or from a text file with one link per line). Handy after reinstalling.',
    'Lưu một tệp văn bản (không chứa mã ghép nối và không chứa link tải) để đính kèm khi báo lỗi.': 'Save a text file (it contains no pairing code and no download links) to attach to a bug report.',
    'Giải nén': 'Extract',
    'File nén có mật khẩu. Bấm chuột phải vào tệp, chọn "Giải nén tại đây" rồi nhập mật khẩu.': 'The archive is password-protected. Right-click the file, choose "Extract here" and enter the password.',
    'File nén bị lỗi hoặc tải chưa trọn vẹn. Hãy thử tải lại, hoặc mở bằng WinRAR để xem chi tiết.': 'The archive is damaged or was not downloaded completely. Try downloading it again, or open it with WinRAR for details.',
    'Không nhận ra định dạng file, hoặc là một phần của bộ nhiều tệp (part1, part2...). Hãy tải đủ các phần rồi mở phần đầu bằng WinRAR.': 'The format was not recognised, or it is one part of a multi-part set (part1, part2...). Download all parts and open the first with WinRAR.',
    'Không tìm thấy chương trình giải nén. Hãy cài WinRAR hoặc 7-Zip.': 'No extraction program was found. Install WinRAR or 7-Zip.',
    'Ổ đĩa không đủ chỗ trống để giải nén.': 'There is not enough free disk space to extract.',
    'Không rõ nguyên nhân. Hãy thử mở file bằng WinRAR để xem thông báo lỗi.': 'The cause is unknown. Try opening the file with WinRAR to see its error message.',
    'Mật khẩu file nén': 'Archive password', 'Hiện mật khẩu': 'Show password', 'Sai mật khẩu, hãy thử lại.': 'Wrong password, please try again.', 'File nén này có mật khẩu.': 'This archive is password-protected.',
    'Đang chuẩn bị…': 'Preparing…', 'Đang giải nén…': 'Extracting…', 'Đã giải nén xong': 'Extraction finished',
    'Thời gian': 'Time', 'Công cụ': 'Tool',
    'Có thể đóng cửa sổ này, việc giải nén vẫn chạy.': 'You can close this window, extraction keeps running.',
    'Vexlo: phát hiện link tải': 'Vexlo: download link found', '{u}\nBấm để tải bằng Vexlo': '{u}\nClick to download with Vexlo',
    'Lấy từ trang phát hành của dự án trên GitHub': 'Taken from the project releases page on GitHub', 'Chạy cùng Windows': 'Start with Windows',
    'Số kết nối mỗi tệp (1–32)': 'Connections per file (1–32)', '8 là mức cân bằng. Một số máy chủ chặn khi quá nhiều kết nối.': '8 is a good balance. Some servers block too many connections.',
    'Số tệp tải cùng lúc (1–10)': 'Simultaneous downloads (1–10)',
    'Các tệp còn lại xếp hàng chờ, tải xong tệp nào thì tệp tiếp theo tự bắt đầu. Ít tệp cùng lúc thì mỗi tệp nhanh hơn.': 'The other files wait in the queue and start as soon as one finishes. Fewer at once means each one is faster.',
    'Giới hạn tốc độ (KB/s, 0 = không giới hạn)': 'Speed limit (KB/s, 0 = unlimited)', 'Áp dụng cho tổng tốc độ của mọi tệp.': 'Applies to the total speed of all files.',
    'Bật lịch tải': 'Enable schedule',
    'Đến giờ bắt đầu, mọi tệp đang tạm dừng (ví dụ chọn "Tải sau") sẽ tự tải. Đến giờ dừng, các tệp đang tải được tạm dừng.': 'At the start time, every paused file (for example those set to "Download later") starts. At the stop time, running downloads are paused.',
    'Bắt đầu lúc': 'Start at', 'Dừng lúc (có thể để trống)': 'Stop at (optional)', 'Các ngày trong tuần': 'Days of the week',
    'Muốn tắt máy sau khi tải xong, chọn "Khi tải xong hết" ở thanh dưới cùng của cửa sổ chính. App cần đang chạy (có thể thu nhỏ xuống khay) đúng giờ hẹn.': 'To shut down after downloads finish, use "When all done" in the bottom bar of the main window. The app must be running (it can sit in the tray) at the scheduled time.',
    'Cổng kết nối': 'Connection port', 'Mã ghép nối': 'Pairing code', 'Chép': 'Copy', 'Cài tiện ích Firefox': 'Install the Firefox extension', 'Mở thư mục tiện ích': 'Open extension folder',
    'Mở Firefox, vào': 'Open Firefox and go to', 'Chọn': 'Click', 'Tải tiện ích tạm thời…': 'Load Temporary Add-on…', 'và chọn tệp': 'and choose the file', 'trong thư mục vừa mở': 'in the folder that just opened',
    'Nếu tiện ích báo không kết nối được, dán mã ghép nối ở trên vào trang cài đặt của tiện ích': 'If the extension says it cannot connect, paste the pairing code above into the extension settings page',
    'Lưu': 'Save', 'Thả link vào đây để tải': 'Drop links here to download',
    // ---- status bar / toasts / main window
    'Số tệp đang tải / số tệp tối đa tải cùng lúc': 'Active downloads / maximum at the same time',
    '{n} đang tải': '{n} active', '{n} đang chờ': '{n} waiting', '{n} tệp': '{n} files', 'Giới hạn: {v}/s': 'Limit: {v}/s',
    '. {n} tệp đang xếp hàng, sẽ tự tải khi có chỗ trống.': '. {n} files are queued and will start when a slot is free.',
    'Trình duyệt: sẵn sàng': 'Browser: ready', 'Trình duyệt: chưa kết nối': 'Browser: not connected', 'Đang lắng nghe cổng {port}': 'Listening on port {port}', 'Chưa sẵn sàng': 'Not ready',
    '(ước tính)': '(estimated)', 'Xóa lỗi ({n})': 'Clear failed ({n})',
    'Xóa kèm tệp': 'Delete with files', 'Xóa cả tệp': 'Delete files too',
    'Xóa {n} mục khỏi danh sách và xóa luôn {m} tệp đã tải trên ổ đĩa? Không thể khôi phục.': 'Remove {n} items from the list and also delete {m} downloaded files from disk? This cannot be undone.',
    ' {n} mục chưa tải xong sẽ bị xóa dữ liệu tải dở.': ' {n} unfinished items will have their partial data deleted.',
    'Xóa {n} mục': 'Delete {n} items', 'Xóa mục này': 'Delete this item', 'Xóa {n} mục khỏi danh sách tải?': 'Remove {n} items from the download list?',
    'Đã lưu lựa chọn. Đổi lại trong Tùy chọn › Chung.': 'Choice saved. Change it in Settings › General.', 'Xóa khỏi danh sách': 'Remove from list',
    'Xóa {n} mục khỏi danh sách{extra}?': 'Remove {n} items from the list{extra}?', ' và xóa luôn tệp đã tải': ' and delete the downloaded files', ' (giữ lại tệp đã tải)': ' (keeping the downloaded files)',
    'Mở tệp': 'Open file', 'Tải lại (làm mới link)': 'Download again (refresh link)', 'Tệp vẫn còn trên ổ đĩa, không cần tải lại. Hãy xóa tệp trước nếu muốn tải lại.': 'The file is still on disk, no need to download it again. Delete the file first if you want it again.', 'Kéo vào trình duyệt để tải lên': 'Drag into a browser to upload', 'Mở thư mục chứa tệp': 'Show in folder', 'Sao chép link': 'Copy link', 'Đã sao chép link': 'Link copied', 'Mở trang web gốc': 'Open original web page',
    'Không có địa chỉ trang gốc': 'No original page address', 'Xóa khỏi danh sách (giữ tệp)': 'Remove from list (keep file)', 'Xóa kèm tệp trên ổ đĩa…': 'Delete with file on disk…',
    '{n} link không hợp lệ': '{n} invalid links', 'Đã thêm {n} tệp': 'Added {n} files', 'Đã thêm {n} tệp (chưa tải)': 'Added {n} files (not started)',
    'Đã chép mã ghép nối': 'Pairing code copied', 'Không chép được': 'Could not copy', 'Đã lưu tùy chọn': 'Settings saved', 'Đã xóa {n} tải bị lỗi': 'Removed {n} failed downloads', 'Xóa các tải bị lỗi': 'Remove failed downloads', 'Xóa {n} tải bị lỗi khỏi danh sách?': 'Remove {n} failed downloads from the list?', ' {m} mục đã tải dở sẽ bị xóa luôn phần đã tải (không thể khôi phục). Muốn giữ lại, hãy bấm Tiếp tục hoặc Làm mới link thay vì xóa.': ' {m} of them are partly downloaded and that data will be deleted too (it cannot be recovered). To keep them, use Resume or Refresh link instead of removing.',
    'Đã xóa các tệp đã xong khỏi danh sách': 'Finished files removed from the list',
    'Sẽ thực hiện khi tệp cuối cùng tải xong (có đếm ngược 60 giây để hủy)': 'Will run when the last file finishes (with a 60-second countdown to cancel)',
    'Cập nhật': 'Updates', 'Kiểm tra cập nhật': 'Check for updates', 'Đang kiểm tra…': 'Checking…',
    'Bạn đang dùng bản mới nhất ({v})': 'You are on the latest version ({v})', 'Đang tải bản {v}…': 'Downloading version {v}…',
    'Đã tải bản {v}. Bấm để khởi động lại và cập nhật.': 'Version {v} is ready. Click to restart and update.', 'Khởi động lại để cập nhật': 'Restart to update',
    'Không kiểm tra được: {e}': 'Could not check: {e}', 'Bản chạy từ mã nguồn không tự cập nhật.': 'A build run from source does not update itself.',
    'Vexlo đang cập nhật': 'Vexlo is updating', 'Đang cập nhật lên bản {v}. Vexlo sẽ tự khởi động lại sau vài giây.': 'Updating to version {v}. Vexlo will restart by itself in a few seconds.',
    'Vexlo đã được cập nhật lên bản {v}.': 'Vexlo has been updated to version {v}.',
    'Cập nhật Vexlo': 'Vexlo update', 'Đang tải bản cập nhật {v}': 'Downloading update {v}', 'Bạn vẫn dùng Vexlo bình thường trong lúc tải.': 'You can keep using Vexlo while it downloads.',
    'Đã tải xong bản {v}': 'Version {v} downloaded', 'Vexlo sẽ cài và khởi động lại khi các tệp đang tải xong.': 'Vexlo will install it and restart when your current downloads finish.',
    'Đang cài bản {v}': 'Installing version {v}', 'Vexlo sẽ tự đóng rồi mở lại sau khoảng một phút. Đây là bình thường, bạn không cần làm gì.': 'Vexlo will close and reopen by itself in about a minute. This is normal, you do not need to do anything.',
    'Đang cài bản {v}. Vexlo sẽ tự mở lại sau khoảng một phút, bạn không cần làm gì.': 'Installing version {v}. Vexlo will reopen by itself in about a minute, you do not need to do anything.',
    'Xem điểm mới của bản này': 'See what is new in this version', 'Xuất nhật ký lỗi': 'Export error log',
    'Chưa có trang phát hành cho bản này.': 'There is no release page for this version yet.', 'Đã lưu nhật ký: {f}': 'Log saved: {f}',
    'Kiểm tra & sửa lỗi': 'Check & repair',
    'Không kiểm tra được': 'Could not check',
    'Tệp cài đặt bị hỏng: đã cất sang một bên và dùng cài đặt mặc định.': 'The settings file was damaged: it was set aside and the defaults are used.',
    'Danh sách tải bị hỏng: đã cất sang một bên (bản sao vẫn nằm trong thư mục dữ liệu).': 'The download list was damaged: it was set aside (the copy is still in the data folder).',
    'Thư mục tải không truy cập được: {f}. Kiểm tra ổ đĩa hoặc chọn thư mục khác trong Cài đặt.': 'The download folder cannot be reached: {f}. Check the drive or pick another folder in Settings.',
    'Đã dọn một tệp đánh dấu cũ.': 'Removed an old marker file.',
    'Vexlo đang khởi động chậm hoặc bị kẹt': 'Vexlo is starting slowly or is stuck',
    'Bạn vẫn có thể cập nhật lên bản mới (thường là cách sửa nhanh nhất) hoặc đặt lại cài đặt. Dữ liệu và danh sách tải không bị xóa.': 'You can still update to a newer version (usually the quickest fix) or reset the settings. Your data and download list are not deleted.',
    'Cài bản mới': 'Install the new version',
    'Đặt lại cài đặt': 'Reset settings',
    'Mở thư mục dữ liệu': 'Open data folder',
    'Khởi động lại': 'Restart',
    'Đang kiểm tra bản mới…': 'Checking for a new version…',
    'Đang tải bản mới…': 'Downloading the new version…',
    'Đã tải xong bản': 'Downloaded version',
    'Bạn đang dùng bản mới nhất.': 'You have the latest version.',
    'Bản chạy thử không có cập nhật.': 'Development builds have no updates.',
    'Đã kiểm tra xong.': 'Check finished.',
    'Lần mở trước bị gián đoạn. Vexlo đã tự kiểm tra dữ liệu và khởi động lại bình thường.': 'The last start was interrupted. Vexlo checked its data by itself and started normally.',
    'Tiến trình tải ngầm không phản hồi: hãy khởi động lại Vexlo.': 'The download engine is not responding: restart Vexlo.',
    'Kết nối với trình duyệt sẵn sàng (cổng {p}).': 'Browser connection is ready (port {p}).',
    'Kết nối với trình duyệt chưa sẵn sàng: {e}': 'Browser connection is not ready: {e}',
    'Đã đăng ký lại cầu nối với trình duyệt.': 'The browser helper was registered again.',
    'Còn {n} việc cần bạn xem ở trên.': '{n} item(s) above need your attention.',
    'Mọi thứ đều ổn.': 'Everything is fine.',
    'Làm mới link ({n})': 'Refresh links ({n})',
    'Làm mới tất cả link lỗi ({n})': 'Refresh all failed links ({n})',
    'Đã ghi nhận. Mở trình duyệt có tiện ích Vexlo, link sẽ được làm mới ngầm ở đó.': 'Noted. Open the browser with the Vexlo extension and the links are refreshed in the background there.',
    'Lấy link mới (chạy ngầm trong trình duyệt) cho mọi tải bị lỗi có trang gốc': 'Get new links (in the background of the browser) for every failed download that has a source page',
    'Làm mới link': 'Refresh link', 'Đang lấy link mới ở chế độ nền, Vexlo tự tải lại khi có link.': 'Getting fresh links in the background; downloads restart by themselves when they arrive.', 'Đang lấy link mới: trang gốc mở trong trình duyệt, Vexlo tự phát video, lấy link rồi tự tải lại. Nếu video không tự chạy, bạn bấm phát.': 'Getting a fresh link: the page opens in your browser, Vexlo plays the video, takes the link and restarts the download. If the video does not start by itself, press play.',
    // ---- progress window
    'Đã tải': 'Downloaded', 'Tải bị lỗi.': 'Download failed.', 'Lần sau khi tải lỗi:': 'Next time a download fails:', 'Giữ cửa sổ': 'Keep window', 'Tự đóng khi xong': 'Close when finished',
    'Hủy tải': 'Cancel download', 'Ẩn': 'Hide', 'Mở thư mục': 'Open folder', 'Đã tải xong': 'Download complete', 'Tất cả tệp đã tải xong.': 'All files have finished downloading.', 'Thực hiện ngay': 'Do it now',
    'Tải bị lỗi: {e}': 'Download failed: {e}', 'không rõ nguyên nhân': 'unknown cause', 'Thiếu cầu nối với ứng dụng (preload).': 'The bridge to the app is missing (preload).',
    'Máy sẽ tắt sau ': 'The PC will shut down in ', 'Máy sẽ chuyển sang chế độ ngủ sau ': 'The PC will go to sleep in ', 'Máy sẽ ngủ đông sau ': 'The PC will hibernate in ', 'Vexlo sẽ thoát sau ': 'Vexlo will quit in ',
    ' giây.': ' seconds.',
    // ---- confirm window
    'Thông tin tải xuống': 'Download info', 'Tự động theo máy chủ': 'Automatic (from server)', 'Chọn thư mục khác': 'Choose another folder', 'Chất lượng video': 'Video quality', 'Kết nối': 'Connections',
    'Lần sau tải ngay, không hiện hộp thoại này. Bật lại trong Tùy chọn.': 'Next time download immediately without this window. Turn it back on in Settings.', 'Không hỏi lại': "Don't ask again", 'Tải ngay': 'Download now',
    'Tải song song và ghép thành MP4': 'Downloaded in parallel and merged into MP4', 'Đang kiểm tra liên kết…': 'Checking the link…', 'Chưa kiểm tra được liên kết': 'Could not check the link',
    'Hỗ trợ tải tiếp, nhiều kết nối': 'Resume supported, multiple connections', 'Không hỗ trợ tải tiếp, dùng 1 kết nối': 'Resume not supported, using 1 connection',
    '{e}. Bạn vẫn có thể thử tải.': '{e}. You can still try to download.', 'Bản tải lỗi trước đó của tệp này sẽ được thay thế.': 'The earlier failed download of this file will be replaced.',
    'Không tìm thấy tác vụ tải này. Có thể nó đã bị hủy.': 'This download was not found. It may have been cancelled.', 'Luồng HLS': 'HLS stream', 'Luồng DASH': 'DASH stream',
    // ---- statuses
    'Hoàn tất': 'Complete', 'Lỗi': 'Error', 'Đang chờ trong hàng đợi': 'Waiting in the queue', 'Đã dừng': 'Paused', 'Chưa bắt đầu': 'Not started',
    '{a}/{b} đoạn': '{a}/{b} segments', '{n} kết nối': '{n} connections', 'Đang chuẩn bị': 'Preparing', 'Đang ghép các đoạn': 'Joining segments', 'Đang xuất MP4': 'Writing MP4',
    '{d} ngày {h} giờ': '{d}d {h}h', '{h} giờ {m} phút': '{h}h {m}m', '{m} phút {s} giây': '{m}m {s}s', '{s} giây': '{s}s',
    'Hôm nay {t}': 'Today {t}', 'Hôm qua {t}': 'Yesterday {t}',
    // ---- engine errors
    'Body quá lớn': 'Body too large', 'JSON không hợp lệ': 'Invalid JSON', 'Không phải manifest DASH hợp lệ': 'Not a valid DASH manifest',
    'Luồng trực tiếp (live DASH) chưa được hỗ trợ': 'Live DASH streams are not supported yet', 'Manifest không có Period': 'Manifest has no Period',
    'Manifest thiếu thông tin thời lượng segment': 'Manifest is missing segment duration info', 'Kết nối bị ngắt sớm': 'Connection closed early',
    'Máy chủ bỏ qua Range': 'The server ignored Range', 'Content-Range không khớp': 'Content-Range mismatch', 'Tệp tải về chưa đủ dung lượng': 'The downloaded file is smaller than expected',
    'Không phải playlist M3U8 hợp lệ': 'Not a valid M3U8 playlist', 'Video được bảo vệ DRM / mã hóa SAMPLE-AES, không thể tải': 'The video is DRM protected / SAMPLE-AES encrypted and cannot be downloaded',
    'Kiểu mã hóa ': 'Unsupported encryption: ', 'URL không hợp lệ': 'Invalid URL', 'Giao thức không hỗ trợ': 'Unsupported protocol', 'Quá nhiều chuyển hướng': 'Too many redirects',
    'Playlist không có luồng video nào': 'The playlist has no video stream', 'Đây là luồng trực tiếp (live), chưa được hỗ trợ': 'This is a live stream, which is not supported yet', 'Playlist rỗng': 'Empty playlist',
    'Video được bảo vệ DRM, không thể tải': 'The video is DRM protected and cannot be downloaded', 'Manifest không có luồng video/audio nào': 'The manifest has no video/audio stream',
    'Không tải được luồng DASH': 'Could not download the DASH stream', 'ffmpeg lỗi': 'ffmpeg error', 'Cần cài ffmpeg để ghép video và âm thanh (đặt ffmpeg.exe vào PATH)': 'ffmpeg is needed to join video and audio (put ffmpeg.exe on PATH)',
    // ---- main process
    'Mở Vexlo': 'Open Vexlo', 'Tạm dừng tất cả': 'Pause all', 'Tiếp tục tất cả': 'Resume all', 'Thoát': 'Quit',
    'Cổng {port} đang được chương trình khác dùng': 'Port {port} is used by another program',
    'Tệp "{f}" đã có trong thư mục này. Bản mới sẽ được lưu thành "{alt}".': 'The file "{f}" already exists in this folder. The new one will be saved as "{alt}".',
    'Đã có trong danh sách tải: {f}': 'Already in the download list: {f}', 'Không tìm thấy tệp (có thể đã bị xóa hoặc di chuyển)': 'File not found (it may have been deleted or moved)',
    'Lịch tải: bắt đầu': 'Schedule: started', 'Đang tải {n} tệp đã hẹn.': 'Downloading {n} scheduled files.', 'Không có tệp nào đang chờ.': 'No files are waiting.',
    // ---- found by the coverage test (test/i18n.test.js): close buttons, update check, errors from the engine
    'Đóng': 'Close', 'File nén': 'Archive', '0 đang tải': '0 active', '0 tệp': '0 files',
    'Máy chủ trả về một trang web thay vì file (link có thể đã hết hạn hoặc cần đăng nhập)': 'The server returned a web page instead of the file (the link may have expired or needs a login)',
    'Quá thời gian chờ khi kiểm tra cập nhật. Thử lại sau.': 'Timed out while checking for updates. Try again later.',
    'Không kết nối được GitHub (mạng, proxy hoặc tường lửa). Thử lại sau.': 'Cannot reach GitHub (network, proxy or firewall). Try again later.',
    'Có bản {v} trên GitHub nhưng không tải được thông tin cập nhật. Tải bản cài mới từ trang Releases của dự án.': 'Version {v} is on GitHub, but its update information could not be loaded. Download the new installer from the project\'s Releases page.',
    'Proxy SOCKS: kết nối bị đóng': 'SOCKS proxy: connection closed', 'Proxy SOCKS: không phải SOCKS5': 'SOCKS proxy: not a SOCKS5 server',
    'Proxy SOCKS yêu cầu đăng nhập': 'The SOCKS proxy requires a login', 'Proxy SOCKS: không có kiểu xác thực phù hợp': 'SOCKS proxy: no matching authentication method',
    'Proxy SOCKS: sai tên hoặc mật khẩu': 'SOCKS proxy: wrong user name or password', 'Proxy SOCKS: lỗi chung': 'SOCKS proxy: general failure',
    'Proxy SOCKS: bị cấm': 'SOCKS proxy: connection not allowed', 'Proxy SOCKS: mạng không tới được': 'SOCKS proxy: network unreachable',
    'Proxy SOCKS: máy đích không tới được': 'SOCKS proxy: host unreachable', 'Proxy SOCKS: đích từ chối kết nối': 'SOCKS proxy: connection refused by the target',
    'Proxy SOCKS: TTL hết hạn': 'SOCKS proxy: TTL expired', 'Proxy SOCKS: lệnh không hỗ trợ': 'SOCKS proxy: command not supported',
    'Proxy SOCKS: kiểu địa chỉ không hỗ trợ': 'SOCKS proxy: address type not supported',
    'Không tải được yt-dlp từ GitHub': 'Could not download yt-dlp from GitHub', 'tải chưa đủ': 'download incomplete', 'tệp tải về không chạy được': 'the downloaded file does not run',
    'Lịch tải: đã dừng': 'Schedule: stopped', 'Các tệp đang tải được tạm dừng theo giờ đã hẹn.': 'Running downloads were paused at the scheduled time.',
  };

  // messages with a value in the middle (the engine stores them in Vietnamese)
  const PATTERNS = [
    [/^Kiểu mã hóa (.+) chưa được hỗ trợ$/, 'Encryption type $1 is not supported'],
    [/^Proxy SOCKS: lỗi (\d+)$/, 'SOCKS proxy: error $1'],
  ];

  let lang = 'vi';
  function setLang(l) { lang = l === 'en' ? 'en' : 'vi'; }
  function getLang() { return lang; }
  function fill(s, vars) { return vars ? String(s).replace(/\{(\w+)\}/g, (m, k) => (k in vars ? vars[k] : m)) : String(s); }
  function lookup(key) {
    if (Object.prototype.hasOwnProperty.call(EN, key)) { return EN[key]; }
    // "Message: detail" (e.g. engine errors carrying a URL or a code): translate the head only.
    const i = String(key).indexOf(': ');
    if (i > 0) {
      const h = key.slice(0, i); const tail = key.slice(i + 2);
      if (Object.prototype.hasOwnProperty.call(EN, h)) { return EN[h] + ': ' + (Object.prototype.hasOwnProperty.call(EN, tail) ? EN[tail] : tail); }
    }
    for (const [re, to] of PATTERNS) { const m = re.exec(key); if (m) { return to.replace(/\$(\d)/g, (x, n) => m[n]); } }
    return key;
  }
  function tr(key, vars) { return fill(lang === 'en' ? lookup(key) : key, vars); }

  /** Translate static text of a document (text nodes + title/placeholder/aria-label) in place. */
  function applyDom(doc) {
    if (lang !== 'en' || !doc) { return; }
    const walker = doc.createTreeWalker(doc.body, 4 /* SHOW_TEXT */);
    const nodes = [];
    for (let n = walker.nextNode(); n; n = walker.nextNode()) { nodes.push(n); }
    for (const n of nodes) {
      const raw = n.nodeValue; const key = raw.replace(/\s+/g, ' ').trim();
      if (!key || !Object.prototype.hasOwnProperty.call(EN, key)) { continue; }
      n.nodeValue = raw.replace(key, EN[key]);
    }
    for (const el of doc.querySelectorAll('[title],[placeholder],[aria-label]')) {
      for (const a of ['title', 'placeholder', 'aria-label']) {
        const v = el.getAttribute(a);
        if (v && Object.prototype.hasOwnProperty.call(EN, v.trim())) { el.setAttribute(a, EN[v.trim()]); }
      }
    }
    if (doc.title && Object.prototype.hasOwnProperty.call(EN, doc.title)) { doc.title = EN[doc.title]; }
    doc.documentElement.lang = 'en';
  }

  function initFromLocation(loc) {
    try { setLang(new URLSearchParams(loc.search).get('lang')); } catch { setLang('vi'); }
  }

  return { EN, tr, setLang, getLang, applyDom, initFromLocation };
}));

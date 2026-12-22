use axum::{
    extract::Request,
    http::header,
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
};
use maud::{Html, html};

#[derive(Clone, Copy, Default)]
pub enum Language {
    #[default]
    English,
    Persian,
}

tokio::task_local!(static LANGUAGE: Language);

pub async fn localize(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let cookie = headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            s.split(';')
                .find_map(|part| part.trim().strip_prefix("rustle_lang="))
        });
    let preferred = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("en");
    let language = match cookie.unwrap_or(preferred).split(['-', ',', ';']).next() {
        Some("fa") => Language::Persian,
        _ => Language::English,
    };
    LANGUAGE.scope(language, next.run(request)).await
}

pub fn current() -> Language {
    LANGUAGE.try_with(|v| *v).unwrap_or_default()
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Self::Persian => "fa",
            Self::English => "en",
        }
    }
    pub fn direction(self) -> &'static str {
        match self {
            Self::Persian => "rtl",
            Self::English => "ltr",
        }
    }
}

pub fn picker() -> Html {
    let (code, name) = match current() {
        Language::Persian => ("en", "English"),
        Language::English => ("fa", "فارسی"),
    };
    html! {
        a.language href=(format!("/admin?lang={code}")) lang=(code) { (name) }
    }
}

pub fn choose(code: &str) -> Response {
    let code = if code == "fa" { "fa" } else { "en" };
    let cookie = format!("rustle_lang={code}; Path=/; Max-Age=31536000; SameSite=Lax");
    ([(header::SET_COOKIE, cookie)], Redirect::to("/admin")).into_response()
}

pub fn t(text: &str) -> &str {
    if matches!(current(), Language::English) {
        return text;
    }
    match text {
        "Welcome back" => "خوش آمدید",
        "Sign in to your workspace." => "برای مدیریت سایت وارد شوید.",
        "Sign in" => "ورود",
        "Sign out" => "خروج",
        "Username or email" => "نام کاربری یا ایمیل",
        "Setup token" => "کلید راه‌اندازی",
        "Username" => "نام کاربری",
        "Email" => "ایمیل",
        "Password" => "رمز عبور",
        "Create your account" => "ساخت حساب کاربری",
        "Set up the first administrator." => "حساب مدیر اصلی را بسازید.",
        "Create account" => "ساخت حساب",
        "Authenticator or recovery code" => "کد ورود دومرحله‌ای یا بازیابی",
        "Single sign-on" => "ورود یکپارچه",
        "Continue with" => "ورود با",
        "Not configured" => "راه‌اندازی نشده",
        "Directory username" => "نام کاربری سازمانی",
        "Content" => "محتوا",
        "Workspace" => "مدیریت",
        "Posts" => "نوشته‌ها",
        "Pages" => "برگه‌ها",
        "Account" => "حساب کاربری",
        "Themes" => "قالب‌ها",
        "Plugins" => "افزونه‌ها",
        "Roles" => "نقش‌ها",
        "Users" => "کاربران",
        "SEO" => "سئو",
        "Viewer" => "مشاهده‌گر",
        "Admin" => "مدیر",
        "Editor" => "ویرایشگر",
        "SEO Manager" => "مدیر سئو",
        "Published" => "منتشرشده",
        "Draft" => "پیش‌نویس",
        "Drafts" => "پیش‌نویس‌ها",
        "New post" => "نوشتهٔ تازه",
        "New page" => "برگهٔ تازه",
        "Search" => "جست‌وجو",
        "All statuses" => "همهٔ وضعیت‌ها",
        "No entries found." => "موردی پیدا نشد.",
        "Filter" => "فیلتر",
        "Newer" => "جدیدتر",
        "Older" => "قدیمی‌تر",
        "Document" => "سند",
        "Title" => "عنوان",
        "Add title" => "عنوان را بنویسید",
        "Slug" => "نامک",
        "Custom fields" => "فیلدهای سفارشی",
        "Save" => "ذخیره",
        "Remove" => "حذف",
        "Permanently delete" => "حذف همیشگی",
        "Active" => "فعال",
        "Build required" => "نیاز به کامپایل",
        "Install" => "نصب",
        "Install a theme" => "نصب قالب",
        "Install a plugin" => "نصب افزونه",
        "Folder" => "پوشه",
        "ZIP archive" => "فایل ZIP",
        "Activate" => "فعال‌سازی",
        "Enable" => "فعال‌سازی",
        "Disable" => "غیرفعال‌سازی",
        "Save settings" => "ذخیرهٔ تنظیمات",
        "Rendering" => "نمایش",
        "Server rendering" => "رندر سمت سرور",
        "Cache in seconds" => "زمان کش به ثانیه",
        "Bundled with this installation" => "همراه این نسخه نصب شده است",
        "Choose the design visitors see. Rustle detects the framework from the package." => {
            "قالب سایت را انتخاب کنید. فریم‌ورک به‌طور خودکار تشخیص داده می‌شود."
        }
        "Activate extensions to run them on their registered hooks." => {
            "با فعال‌سازی هر افزونه، کد آن روی هوک‌های ثبت‌شده اجرا می‌شود."
        }
        "Include theme.md and index.html or dist/index.html." => {
            "قالب باید شامل theme.md و index.html یا dist/index.html باشد."
        }
        "Include plugin.md and plugin.wasm. New plugins start disabled." => {
            "افزونه به plugin.md و plugin.wasm نیاز دارد و پس از نصب غیرفعال است."
        }
        "Up to 16 MiB." => "حداکثر ۱۶ مگابایت.",
        "Current password" => "رمز عبور فعلی",
        "New password" => "رمز عبور جدید",
        "Two-factor authentication" => "ورود دومرحله‌ای",
        "Authenticator code" => "کد تأیید",
        "Set up Google Authenticator" => "اتصال Google Authenticator",
        "Scan with Google Authenticator and enter the six-digit code." => {
            "با Google Authenticator اسکن کنید و کد شش‌رقمی را وارد کنید."
        }
        "Recovery code" => "کد بازیابی",
        "Keep this one-time code somewhere safe." => "این کد یک‌بارمصرف را در جای امنی نگه دارید.",
        "Continue" => "ادامه",
        "Role" => "نقش",
        "Change role" => "تغییر نقش",
        "Add user" => "افزودن کاربر",
        "Initial password" => "رمز اولیه",
        "Owner" => "مالک",
        "Managed by your identity provider." => {
            "مدیریت این حساب در سامانهٔ ورود سازمان انجام می‌شود."
        }
        "Check your sign-in details and use a fresh code." => {
            "اطلاعات ورود را بررسی و از کد تازه استفاده کنید."
        }
        "Use at least 15 characters and at most 512 bytes." => {
            "رمز باید حداقل ۱۵ نویسه و حداکثر ۵۱۲ بایت باشد."
        }
        "Block tools" => "ابزارهای بلوک",
        "Block type" => "نوع بلوک",
        "Add block" => "افزودن بلوک",
        "Paragraph" => "بند",
        "Heading 2" => "تیتر ۲",
        "Heading 3" => "تیتر ۳",
        "Heading 4" => "تیتر ۴",
        "Quote" => "نقل قول",
        "Bulleted list" => "فهرست نشانه‌دار",
        "Numbered list" => "فهرست شماره‌دار",
        "Image" => "تصویر",
        "Video" => "ویدئو",
        "Audio" => "صدا",
        "File" => "فایل",
        "Gallery" => "گالری",
        "Cover" => "روی جلد",
        "Code" => "کد",
        "Separator" => "جداکننده",
        "Button" => "دکمه",
        "Table" => "جدول",
        "Spacer" => "فاصله",
        "Details" => "جزئیات",
        "Question" => "پرسش",
        "How-to step" => "مرحلهٔ آموزش",
        "Verse" => "شعر",
        "Columns" => "ستون‌ها",
        "Pullquote" => "نقل‌قول برجسته",
        "Embed link" => "پیوند جاسازی",
        "Move up" => "بالا بردن",
        "Move down" => "پایین آوردن",
        "Bold" => "پررنگ",
        "Italic" => "مورب",
        "Inline code" => "کد درون‌خطی",
        "Strikethrough" => "خط‌خورده",
        "Duplicate" => "تکثیر",
        "Drag" => "جابه‌جایی",
        "Alignment" => "تراز",
        "Left" => "چپ",
        "Right" => "راست",
        "Center" => "وسط",
        "Wide" => "عریض",
        "Auto" => "خودکار",
        "Link" => "پیوند",
        "Label" => "برچسب",
        "Alternative text" => "متن جایگزین",
        "Type / to choose a block" => "برای انتخاب بلوک / بزنید",
        "List view" => "فهرست بلوک‌ها",
        "Close" => "بستن",
        "Preview" => "پیش‌نمایش",
        "SEO title" => "عنوان سئو",
        "Meta description" => "توضیحات متا",
        "Canonical URL" => "نشانی اصلی",
        "Focus keyphrase" => "عبارت کلیدی",
        "Undo" => "برگرداندن",
        "Redo" => "انجام مجدد",
        "Featured image" => "تصویر شاخص",
        "Excerpt" => "چکیده",
        "Upload" => "بارگذاری",
        "Media" => "رسانه‌ها",
        "Choose a file" => "انتخاب فایل",
        "Connect a RustFS bucket to upload files." => {
            "برای بارگذاری فایل یک باکت RustFS متصل کنید."
        }
        "Anyone with the link can open an uploaded file." => {
            "هر کسی که پیوند فایل را داشته باشد می‌تواند آن را ببیند."
        }
        "Set up Rustle" => "راه‌اندازی Rustle",
        "Setup code from your terminal" => "کد راه‌اندازی نمایش‌داده‌شده در ترمینال",
        "Database" => "پایگاه داده",
        "Database file" => "فایل پایگاه داده",
        "Database user" => "نام کاربری پایگاه داده",
        "Database password" => "رمز پایگاه داده",
        "Host" => "میزبان",
        "Port" => "پورت",
        "Create workspace" => "ساخت سایت",
        "Check the setup code in your terminal." => "کد راه‌اندازی ترمینال را بررسی کنید.",
        "Cannot connect. Check the database settings and try again." => {
            "اتصال برقرار نشد. تنظیمات پایگاه داده را بررسی کنید."
        }
        "Markdown mode" => "حالت مارک‌داون",
        "Highlight" => "برجسته کردن",
        "Subscript" => "زیرنویس",
        "Superscript" => "بالانویس",
        "Underline" => "زیرخط",
        "Unlink" => "حذف پیوند",
        "Clear formatting" => "پاک کردن قالب‌بندی",
        "Choose image" => "انتخاب تصویر",
        "Apply" => "اعمال",
        "Revisions" => "نسخه‌های پیشین",
        "Discard" => "نادیده گرفتن",
        "Recover autosave" => "بازیابی ذخیرهٔ خودکار",
        "Unsaved" => "ذخیره نشده",
        "Autosaved" => "ذخیرهٔ خودکار",
        "Autosave failed" => "ذخیرهٔ خودکار ناموفق بود",
        "Settings" => "تنظیمات",
        "Heading 5" => "تیتر ۵",
        "Heading 6" => "تیتر ۶",
        "Preformatted" => "از پیش قالب‌بندی‌شده",
        "Checklist" => "چک‌لیست",
        "Notice" => "اطلاعیه",
        "Media & text" => "رسانه و متن",
        "Row" => "ردیف",
        "Stack" => "چیدمان عمودی",
        "Group" => "گروه",
        "Buttons" => "دکمه‌ها",
        "Social links" => "پیوندهای اجتماعی",
        "Table of contents" => "فهرست مطالب",
        "Footnotes" => "پانویس‌ها",
        "Page break" => "شکست صفحه",
        "Read more" => "ادامهٔ مطلب",
        "Address" => "نشانی",
        "Definition list" => "فهرست تعریف‌ها",
        "Callout" => "نکته",
        "Rating" => "امتیاز",
        "Progress" => "پیشرفت",
        "Full width" => "تمام‌عرض",
        "Block settings" => "تنظیمات بلوک",
        "Style" => "سبک",
        "Default" => "پیش‌فرض",
        "Large" => "بزرگ",
        "Small" => "کوچک",
        "Accent" => "رنگ تأکیدی",
        "Muted" => "کم‌رنگ",
        "Boxed" => "کادردار",
        "Outline" => "دورخط",
        "Rounded" => "گرد",
        "HTML anchor" => "شناسهٔ HTML",
        "Lock position" => "قفل موقعیت",
        "Editor preferences" => "تنظیمات ویرایشگر",
        "Spotlight" => "تمرکز بر بلوک",
        "Distraction free" => "بدون مزاحمت",
        "Floating toolbar" => "نوار ابزار شناور",
        "Fullscreen" => "تمام‌صفحه",
        "Shortcuts" => "میانبرها",
        "Patterns" => "الگوها",
        "Feature story" => "گزارش ویژه",
        "Questions and answers" => "پرسش و پاسخ",
        "Introduction" => "معرفی",
        "Call to action" => "دعوت به اقدام",
        "Select block" => "انتخاب بلوک",
        "Image link" => "پیوند تصویر",
        "Citation" => "منبع نقل‌قول",
        "Cornerstone content" => "محتوای شاخص",
        "Internal link suggestions" => "پیشنهاد پیوند داخلی",
        "Synonyms" => "مترادف‌ها",
        "Related keyphrases" => "عبارت‌های مرتبط",
        "Use title and excerpt" => "استفاده از عنوان و چکیده",
        "Analysis & readability" => "تحلیل و خوانایی",
        "words" => "واژه",
        "mentions" => "تکرار",
        "Social previews" => "پیش‌نمایش اجتماعی",
        "Social title" => "عنوان شبکهٔ اجتماعی",
        "Social description" => "توضیحات شبکهٔ اجتماعی",
        "Social image" => "تصویر شبکهٔ اجتماعی",
        "X title" => "عنوان در X",
        "X description" => "توضیحات در X",
        "X image" => "تصویر در X",
        "Schema & indexing" => "داده‌های ساختاریافته و نمایه‌سازی",
        "Author" => "نویسنده",
        "Publication date (ISO 8601)" => "تاریخ انتشار (ISO 8601)",
        "Page type" => "نوع صفحه",
        "Article type" => "نوع مقاله",
        "Image preview" => "پیش‌نمایش تصویر",
        "Add a focus keyphrase" => "عبارت کلیدی تعیین کن",
        "Use the keyphrase in the title" => "عبارت کلیدی در عنوان باشد",
        "Use the keyphrase in the slug" => "عبارت کلیدی در نامک باشد",
        "Introduce the keyphrase early" => "عبارت کلیدی را در شروع متن بیاور",
        "Use the keyphrase in the description" => "عبارت کلیدی در توضیحات باشد",
        "Use the keyphrase in a heading" => "عبارت کلیدی در یک تیتر باشد",
        "Avoid keyword stuffing" => "عبارت کلیدی را بیش از حد تکرار نکن",
        "Cover related keyphrases" => "عبارت‌های مرتبط را پوشش بده",
        "Keep the title between 30 and 60 characters" => "عنوان بین ۳۰ تا ۶۰ نویسه باشد",
        "Write a description of 120 to 160 characters" => "توضیحات بین ۱۲۰ تا ۱۶۰ نویسه باشد",
        "Add enough detail" => "جزئیات کافی ارائه کن",
        "Add internal links" => "پیوند داخلی اضافه کن",
        "Cite external sources" => "به منابع بیرونی ارجاع بده",
        "Describe images with alternative text" => "برای تصاویر متن جایگزین بنویس",
        "Break up long paragraphs" => "بندهای بلند را کوتاه کن",
        "Use headings for long sections" => "برای بخش‌های بلند تیتر بگذار",
        "Keep sentences concise" => "جمله‌ها را کوتاه نگه دار",
        "Vary sentence openings" => "شروع جمله‌ها متنوع باشد",
        "Prefer active sentences" => "از جمله‌های معلوم استفاده کن",
        "Connect ideas with transitions" => "ایده‌ها را با کلمات ربط به هم وصل کن",
        "Keep English easy to read" => "خواندن متن انگلیسی آسان باشد",
        "Review potentially exclusionary wording" => "واژه‌های تبعیض‌آمیز احتمالی را بررسی کن",
        "Site identity" => "هویت سایت",
        "Site name" => "نام سایت",
        "Home heading" => "عنوان خانه",
        "Public URL" => "نشانی عمومی",
        "Site description" => "توضیحات سایت",
        "Language" => "زبان",
        "Locale" => "زبان و منطقه",
        "Home label" => "نام صفحهٔ خانه",
        "Title separator" => "جداکنندهٔ عنوان",
        "Search templates" => "الگوهای جست‌وجو",
        "Post title" => "عنوان نوشته",
        "Post description" => "توضیحات نوشته",
        "Page title" => "عنوان صفحه",
        "Page description" => "توضیحات صفحه",
        "Organization & profiles" => "سازمان و پروفایل‌ها",
        "Organization" => "سازمان",
        "Logo URL" => "نشانی لوگو",
        "Default social image" => "تصویر پیش‌فرض شبکه‌های اجتماعی",
        "X account" => "حساب X",
        "Profile URLs" => "نشانی پروفایل‌ها",
        "Local business" => "کسب‌وکار محلی",
        "Business type" => "نوع کسب‌وکار",
        "Street" => "خیابان",
        "City" => "شهر",
        "Region" => "منطقه",
        "Postal code" => "کدپستی",
        "Country" => "کشور",
        "Telephone" => "تلفن",
        "Opening hours" => "ساعت کاری",
        "Site verification" => "تأیید مالکیت سایت",
        "Crawling & feeds" => "خزش و خوراک‌ها",
        "Extra robots.txt directives" => "دستورهای اضافی robots.txt",
        "Before RSS excerpt" => "پیش از چکیدهٔ RSS",
        "After RSS excerpt" => "پس از چکیدهٔ RSS",
        "Hide the whole site from search" => "پنهان کردن کل سایت از جست‌وجو",
        "Exclude posts" => "حذف نوشته‌ها از نمایه",
        "Exclude pages" => "حذف صفحه‌ها از نمایه",
        "Breadcrumbs" => "مسیر راهنما",
        "Slack previews" => "پیش‌نمایش اسلک",
        "XML sitemaps" => "نقشه‌های XML سایت",
        "News sitemap" => "نقشهٔ اخبار",
        "Video sitemap" => "نقشهٔ ویدئوها",
        "Entity" => "نوع ناشر",
        "Person" => "شخص",
        "Features & indexing" => "امکانات و نمایه‌سازی",
        "Redirects" => "تغییر مسیرها",
        "One rule per line. Use 301, 302, 307, 308, 410 or 451." => {
            "هر قانون را در یک خط با کد ۳۰۱، ۳۰۲، ۳۰۷، ۳۰۸، ۴۱۰ یا ۴۵۱ وارد کن."
        }
        "Content audit" => "ارزیابی محتوا",
        "Import & export" => "درون‌ریزی و برون‌بری",
        "Copy the current JSON or replace it with an exported configuration." => {
            "تنظیمات فعلی را در قالب JSON کپی کن یا تنظیمات قبلی را جایگزین کن."
        }
        "Import configuration" => "درون‌ریزی تنظیمات",
        "incoming links" => "پیوند ورودی",
        "Orphaned" => "بدون پیوند ورودی",
        "Review stale content" => "نیاز به بازبینی",
        "Duplicate keyphrase" => "عبارت کلیدی تکراری",
        "Missing description" => "بدون توضیحات",
        "Broken link" => "پیوند خراب",
        "Quick edit" => "ویرایش سریع",
        _ => text,
    }
}

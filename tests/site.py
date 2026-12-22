"""Two listeners, public themes, cache invalidation and discovery."""
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import secrets
from shutil import copytree
import subprocess
from tempfile import TemporaryDirectory
from urllib.error import HTTPError
from urllib.request import Request, urlopen
import xml.etree.ElementTree as ET


def put(path, value):
    req = Request(api + "/admin" + path, json.dumps(value).encode(), method="PUT",
                  headers={"Authorization": "Bearer " + token, "Content-Type": "application/json"})
    with urlopen(req, timeout=10) as result:
        return json.load(result) if result.status == 200 else None


def get(path, status=200, cache=None):
    try:
        result = urlopen(site + path, timeout=10)
    except HTTPError as error:
        result = error
    with result:
        assert result.status == status, (path, result.status, result.read()[:150])
        if cache:
            assert result.headers["x-rustle-cache"] == cache
        return result.read().decode()


with TemporaryDirectory() as folder:
    root = Path(folder)
    copytree("themes/Asar", root/"themes"/"Asar")
    theme = root/"themes"/"Custom"
    theme.mkdir()
    (theme/"theme.md").write_text("name: Custom")
    (theme/"index.html").write_text("{{head}}<h1>{{title}}</h1>{{mount}}{{client}}")
    (theme/"about.html").write_text("<h1>About {{site}}</h1>")
    (theme/"posts").mkdir()
    (theme/"posts"/"entry.html").write_text("{{fields.extra}} {{content}} <script type='application/json'>{{page}}</script>")
    (theme/".env").write_text("hidden")
    (theme/"package.json").write_text('{"dependencies":{"vue":"*"}}')
    if os.name != "nt":
        (theme/"link.css").symlink_to(root/"outside.css")
        (root/"outside.css").write_text("hidden")
    token = secrets.token_hex()
    env = dict(os.environ, RUSTLE_BIND="127.0.0.1:0", RUSTLE_TOKEN=token,
               DATABASE_URL="sqlite::memory:", RUSTLE_SITE_BIND="127.0.0.1:0",
               RUSTLE_HOME=folder, RUSTLE_ROOT=folder, RUSTLE_INDEXNOW_KEY='rustle-example-key')
    server = subprocess.Popen([os.getenv("RUSTLE_BIN", "target/debug/rustle")],
                              env=env, stderr=subprocess.PIPE, text=True)
    try:
        api = server.stderr.readline().split()[-1]
        site = server.stderr.readline().split()[-1]
        assert get("/rustle-example-key.txt") == "rustle-example-key"
        assert "Latest posts" in get("/", cache="miss")
        get("/", cache="hit")
        content = dict(title="Story", body="A story", published=True)
        put("/pages/imported",dict(content,body="Start\nNext\n\nسلام <script>x()</script>"))
        imported=get("/pages/imported")
        assert 'Start<br>Next</p><p dir="auto">سلام &lt;script&gt;' in imported
        put("/posts/entry", content)
        put("/pages/start", content)
        put("/posts/private", dict(content, published=False, title="Private"))
        assert "Story" in get("/", cache="miss")
        assert "Private" not in get("/")
        get("/posts/private", 404)
        get("/api/posts/private", 404)
        get("/admin", 404)
        get("/api/admin/posts", 404)
        assert json.loads(get("/api/posts/entry"))["title"] == "Story"
        assert "A story" in get("/posts/entry", cache="miss")
        get("/posts/entry", cache="hit")
        put("/posts/entry", dict(content, published=False))
        get("/posts/entry", 404)
        settings = {"siteName":"Paper & pen", "baseUrl":"https://site.test/",
                    "redirects":[{"from":"/old/*","to":"/pages/$1","status":301},
                                 {"from":"/removed","status":410}]}
        put("/seo", settings)
        put("/posts/invisible", dict(content, fields={"seo":{"noindex":True}}))
        fields = {"extra":"{{head}} <strong>", "seo":{"title":"%%title%% / %%site%%",
                  "description":"Close </script> and <script>bad()</script>",
                  "socialImage":"/opengraph.png", "nofollow":True},
                  "blocks":[{"type":"faq","label":"Question","text":"**Answer**"}]}
        put("/posts/entry", dict(content, body="Question\n**Answer**", fields=fields))
        entry = get("/posts/entry")
        assert "<strong>Answer</strong>" in entry
        assert "<title>Story / Paper &amp; pen</title>" in entry
        assert "https://site.test/opengraph.png" in entry and "nofollow" in entry
        assert "<script>bad()" not in entry and "FAQPage" in entry
        assert json.loads(get("/seo/posts/entry"))["canonical"] == "https://site.test/posts/entry"
        assert "noindex" in get("/posts/invisible")
        assert "site.test/sitemap.xml" in get("/robots.txt")
        for path in ["/sitemap.xml", "/posts-sitemap.xml", "/pages-sitemap.xml", "/rss.xml", "/llms.txt"]:
            response = get(path)
            if path.endswith(".xml"):
                ET.fromstring(response)
            assert "invisible" not in response and "private" not in response
        assert "/posts/entry" in get("/posts-sitemap.xml")
        gallery = {"type":"gallery", "text":"Photos", "url":"/first.jpg /second.jpg /first.jpg"}
        put("/pages/gallery", dict(content,body="Photos",fields={"blocks":[gallery]}))
        group = {"id": 1, "layout": "grid"}
        blocks = [{"type":"toc"}, {"type":"h2", "text":"Gallery", "group":group}, dict(gallery,group=group)]
        put("/pages/layout",dict(content,body="\n\nGallery\n\nPhotos",fields={"blocks":blocks}))
        layout = get("/pages/layout")
        assert 'class="grid"' in layout and 'id="heading-2"' in layout
        assert 'href="#heading-2"' in layout and '<figcaption>Photos</figcaption>' in layout
        images = get("/pages-sitemap.xml")
        assert images.count("site.test/first.jpg") == images.count("site.test/second.jpg") == 2
        ET.fromstring(images)
        assert "A story" in get("/old/start")
        get("/removed", 410)
        settings.update(news=True, video=True, business="LocalBusiness", city="Oslo")
        put("/seo",settings)
        put("/posts/news", dict(content,body="A video",fields={"featured":"/cover.png",
            "blocks":[{"type":"video","text":"A video","url":"/tour.mp4"}],
            "seo":{"articleType":"NewsArticle","published":datetime.now(timezone.utc).isoformat()}}))
        assert "LocalBusiness" in get("/schema.json") and "VideoObject" in get("/posts/news")
        assert "video-sitemap" in get("/sitemap.xml")
        for path,match in [("/news-sitemap.xml","/posts/news"),("/video-sitemap.xml","/tour.mp4")]:
            body = get(path)
            ET.fromstring(body)
            assert match in body
        clip = {"type":"video", "url":"/demo.mp4", "text":"A demo",
                "media":{"poster":"/frame.jpg", "width":320, "ratio":"16:9", "loop":True, "autoplay":True}}
        put("/posts/movie", dict(content,body=clip["text"], fields={"blocks":[clip]}))
        movie = get("/posts/movie")
        assert 'width="320"' in movie and 'data-ratio="16:9"' in movie
        assert 'poster="/frame.jpg"' in movie and 'loop muted autoplay' in movie
        assert '"thumbnailUrl":"https://site.test/frame.jpg"' in movie
        assert "<video:thumbnail_loc>https://site.test/frame.jpg</video:thumbnail_loc>" in get("/video-sitemap.xml")
        clip["media"]["poster"] = "javascript:alert(1)"
        put("/posts/movie", dict(content,body=clip["text"], fields={"blocks":[clip]}))
        assert "javascript:" not in get("/posts/movie") and "frame.jpg" not in get("/video-sitemap.xml")
        widgets = [
            {"type":"site-title"}, {"type":"latest-posts","text":"10"},
            {"type":"page-list","text":"10"}, {"type":"custom-field","text":"weather"},
            {"type":"tabs","text":"One|A\nTwo|B"},
            {"type":"accordion","text":"Question|Answer"},
            {"type":"playlist","url":"/first.ogg /second.wav","text":"First\nSecond"}
        ]
        widget_body = "\n\n".join(b.get("text","") for b in widgets)
        put("/pages/widgets", dict(content,body=widget_body,
            fields={"weather":"<b>Clear</b>", "blocks": widgets}))
        output = get("/pages/widgets")
        assert "Private" not in output and "/posts/private" not in output
        assert "/posts/entry" in output and "/pages/start" in output
        assert "&lt;b&gt;Clear&lt;/b&gt;" in output and "<b>Clear</b>" not in output
        assert output.count("<audio ")==2 and "<details name=" in output and 'class="tabs"' in output
        put("/theme", {"name":"Asar"})
        assert "/paper.css" in get("/", cache="miss")
        assert "All pages" in get("/pages/start")
        assert "Georgia" in get("/paper.css")
        put("/theme", {"name":"Custom", "cache_seconds":0, "ssr":False})
        assert "/client.js" in get("/", cache="bypass")
        assert "About Paper &amp; pen" in get("/about")
        assert "{{head}} &lt;strong&gt;" in get("/posts/entry")
        assert "<script>bad()" not in get("/posts/entry")
        for path in ["/.env","/theme.md","/package.json","/link.css","/../outside.css"]:
            get(path, 404)
        put("/theme", {"name":"Custom","ssr":True})
        assert "/client.js" not in get("/")
        assert "/posts/entry" in get("/")
        print("Site, SSR, theme layouts, cache, SEO, isolation and draft privacy passed")
    finally:
        server.terminate()
        errors = server.communicate(timeout=10)[1]
        if errors:
            print(errors[:400])

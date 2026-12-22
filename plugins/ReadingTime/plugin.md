---
name: Reading time
description: Show estimated minutes for every post, including earlier posts.
version: 1.0.0
features: 225 words per minute, Unicode whitespace
hooks: content.after_read
priority: 20
---
Use `fields.reading_minutes` on a post or `{{fields.reading_minutes}}` in an HTML theme.
The estimate is computed on read and disappears as soon as the extension is disabled.

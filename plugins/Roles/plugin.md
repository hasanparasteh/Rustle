---
name: Roles
version: 1.0
description: Enforce account permissions in both the panel and the admin API.
features: Admin, Editor, SEO Manager, Viewer
hooks: auth.authorize
---
Rustle registers this trusted policy with the admin adapter. A runtime extension cannot turn off access checks or grant itself a role.

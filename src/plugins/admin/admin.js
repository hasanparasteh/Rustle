const $ = (id) => document.getElementById(id);
const tabs = document.querySelectorAll("[data-tab]");
let token, kind, offset, dirty, timer;

function notify(message, error = false) {
  clearTimeout(timer);
  $("note").classList.toggle("error", error);
  $("note").textContent = message;
  if (!error) timer = setTimeout(() => ($("note").textContent = ""), 3000);
}

function bind(element, action, event = "click") {
  element.addEventListener(event, async (e) => {
    e.preventDefault();
    document.body.inert = true;
    try {
      await action();
    } catch (error) {
      notify(error.message, true);
    } finally {
      document.body.inert = false;
    }
  });
}

async function request(path, method = "GET", data, allowMissing = false) {
  const response = await fetch(path, {
    method,
    headers: {
      Authorization: "Bearer " + token,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(data),
  });
  if (response.status === 401) throw Error("Invalid admin token");
  if (allowMissing && response.status === 404) return null;
  if (!response.ok) throw Error((await response.text()) || response.statusText);
  if (response.status !== 204) return response.json();
}

function show(id) {
  dirty = false;
  notify("");
  for (const view of document.querySelectorAll("main > form, main > section"))
    view.hidden = view.id !== id;
  for (const tab of tabs)
    tab.setAttribute("aria-current", tab.dataset.tab === kind);
  window.scrollTo(0, 0);
}

function row(entry) {
  const button = document.createElement("button");
  button.className = "row";
  const name = document.createElement("span");
  name.textContent = entry.title;
  const slug = document.createElement("small");
  slug.textContent = "/" + kind + "/" + entry.slug;
  name.append(slug);
  const state = document.createElement("b");
  state.textContent = entry.published ? "Published" : "Draft";
  if (entry.published) state.className = "live";
  const date = document.createElement("time");
  date.textContent = new Date(entry.updated).toLocaleDateString();
  button.append(name, state, date);
  bind(button, async () =>
    edit(await request("/admin/" + kind + "/" + entry.slug)),
  );
  return button;
}

async function openTab(tab, start = 0) {
  if (tab === "themes") {
    const theme = await request("/theme");
    $("framework").value = theme.name;
    $("ssr").checked = theme.ssr;
    $("seconds").value = theme.cache_seconds;
    kind = tab;
    show("themes");
    return;
  }
  const entries = await request("/admin/" + tab + "?offset=" + start);
  kind = tab;
  offset = start;
  $("heading").textContent = kind === "posts" ? "Posts" : "Pages";
  $("create").textContent = "New " + kind.slice(0, -1);
  $("rows").replaceChildren(...entries.map(row));
  if (!entries.length) {
    const empty = document.createElement("p");
    empty.textContent = offset ? "No older entries." : "No " + kind + " yet.";
    $("rows").append(empty);
  }
  $("prev").hidden = !offset;
  $("next").hidden = entries.length < 50;
  show("list");
}

function edit(entry) {
  $("editing").textContent = (entry ? "Edit " : "New ") + kind.slice(0, -1);
  $("title").value = entry?.title ?? "";
  $("slug").value = entry?.slug ?? "";
  $("slug").readOnly = !!entry;
  $("body").value = entry?.body ?? "";
  $("published").checked = !!entry?.published;
  $("fields").value = JSON.stringify(entry?.fields ?? {}, null, 2);
  document.querySelector("details").open = false;
  $("remove").hidden = !entry;
  show("editor");
}

const discard = () => !dirty || confirm("Discard unsaved changes?");
const path = () => "/admin/" + kind + "/" + $("slug").value;
for (const tab of tabs) bind(tab, () => discard() && openTab(tab.dataset.tab));
for (const id of ["editor", "themes"]) $(id).oninput = () => (dirty = true);
window.onbeforeunload = (e) => {
  if (dirty) {
    e.preventDefault();
    e.returnValue = true;
  }
};

bind(
  $("login"),
  async () => {
    token = $("token").value;
    $("token").value = "";
    await openTab("posts");
    document.querySelector("nav").hidden = $("logout").hidden = false;
  },
  "submit",
);
bind($("logout"), () => {
  if (discard()) {
    dirty = false;
    location.reload();
  }
});
bind($("prev"), () => openTab(kind, offset - 50));
bind($("next"), () => openTab(kind, offset + 50));
bind($("create"), () => edit());
bind($("cancel"), () => discard() && show("list"));
bind($("remove"), async () => {
  if (!confirm("Delete “" + $("title").value + "” permanently?")) return;
  await request(path(), "DELETE");
  show("list");
  await openTab(kind);
  notify("Deleted");
});
bind(
  $("editor"),
  async () => {
    const fields = JSON.parse($("fields").value);
    if (!fields || typeof fields !== "object" || Array.isArray(fields))
      throw Error("Custom fields must be a JSON object");
    if (!$("slug").readOnly && (await request(path(), "GET", undefined, true)))
      throw Error("That slug already exists");
    await request(path(), "PUT", {
      title: $("title").value,
      body: $("body").value,
      published: $("published").checked,
      fields,
    });
    show("list");
    await openTab(kind);
    notify("Saved");
  },
  "submit",
);
bind(
  $("themes"),
  async () => {
    await request("/admin/theme", "PUT", {
      name: $("framework").value,
      ssr: $("ssr").checked,
      cache_seconds: Number($("seconds").value),
    });
    dirty = false;
    notify("Theme saved");
  },
  "submit",
);

import Theme from "./Theme.svelte";

export async function render(page) {
  if (SSR)
    return (await import("svelte/server")).render(Theme, { props: { page } })
      .body;
  (await import("svelte")).mount(Theme, {
    target: document.querySelector("rustle-root"),
    props: { page },
  });
}

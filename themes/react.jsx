import React from "react";

function Theme({ page }) {
  return page.links ? (
    <>
      {page.links.map((link) => (
        <a key={link.href} href={link.href}>
          {link.title}
        </a>
      ))}
    </>
  ) : (
    <article>{page.body}</article>
  );
}

export async function render(page) {
  const view = <Theme page={page} />;
  if (SSR) return (await import("react-dom/server")).renderToString(view);
  (await import("react-dom/client"))
    .createRoot(document.querySelector("rustle-root"))
    .render(view);
}

import "@angular/compiler";
import { Component, InjectionToken, inject } from "@angular/core";
import { bootstrapApplication } from "@angular/platform-browser";

const PAGE = new InjectionToken("page");
class Theme {
  page = inject(PAGE);
}
Component({
  selector: "rustle-root",
  standalone: true,
  template: `
    @if (page.links) {
      @for (link of page.links; track link.href) {
        <a [href]="link.href">{{ link.title }}</a>
      }
    } @else { <div [innerHTML]="page.html"></div> }`,
})(Theme);

export async function render(page) {
  const providers = [{ provide: PAGE, useValue: page }];
  if (!SSR) return bootstrapApplication(Theme, { providers });
  const { renderApplication, provideServerRendering } =
    await import("@angular/platform-server");
  providers.push(provideServerRendering());
  const html = await renderApplication(
    (ctx) => bootstrapApplication(Theme, { providers }, ctx),
    {
      document: "<html><body><rustle-root></rustle-root></body></html>",
    },
  );
  return html.match(/<rustle-root[^>]*>([\s\S]*)<\/rustle-root>/)[1];
}

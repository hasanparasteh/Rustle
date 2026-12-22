import { createApp } from "vue";

const Theme = {
  props: ["page"],
  template: `
    <template v-if="page.links">
      <a v-for="link in page.links" :key="link.href" :href="link.href">{{ link.title }}</a>
    </template>
    <article v-else>{{ page.body }}</article>`,
};

export async function render(page) {
  const app = createApp(Theme, { page });
  if (SSR) return (await import("vue/server-renderer")).renderToString(app);
  app.mount("rustle-root");
}

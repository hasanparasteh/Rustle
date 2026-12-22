<script>
  let { page } = $props();
</script>

{#if page.links}
  {#each page.links as link (link.href)}
    <a href={link.href}>{link.title}</a>
  {/each}
{:else}
  {@html page.html}
{/if}

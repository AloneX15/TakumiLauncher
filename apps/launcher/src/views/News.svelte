<script>
  import { onMount } from 'svelte';
  import { invoke, openExternal } from '../lib/api.js';
  import { appInfo } from '../lib/stores.js';
  import { locale, t } from '../lib/i18n.js';

  const CATEGORIES = ['news', 'update', 'blog'];
  $: dateFormat = new Intl.DateTimeFormat($locale, {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
  });

  let posts = [];
  let loading = true;
  let error = null;

  async function load() {
    loading = true;
    error = null;
    try {
      posts = await invoke('get_news');
    } catch (e) {
      error = String(e);
    }
    loading = false;
  }

  onMount(load);
</script>

<header class="row">
  <div>
    <h1>{$t('nav.news')}</h1>
    <p class="muted">{$t('news.intro')}</p>
  </div>
  <div class="spacer" />
  <button on:click={load} disabled={loading}>{$t('news.refresh')}</button>
  {#if $appInfo}
    <button on:click={() => openExternal(`${$appInfo.web_url}/noticias`)}>{$t('news.openWeb')}</button>
  {/if}
</header>

{#if loading && posts.length === 0}
  <p class="muted">{$t('news.loading')}</p>
{:else if error}
  <div class="card">
    <p>{error}</p>
    <button on:click={load}>{$t('common.retry')}</button>
  </div>
{:else if posts.length === 0}
  <div class="card muted">{$t('news.empty')}</div>
{:else}
  <div class="list">
    {#each posts as post (post.slug)}
      <button class="card post" on:click={() => openExternal(post.url)}>
        <div class="row meta">
          <span class="badge accent">{CATEGORIES.includes(post.category) ? $t(`news.category.${post.category}`) : post.category}</span>
          {#if post.published_at}
            <span class="muted small">{dateFormat.format(new Date(post.published_at))}</span>
          {/if}
        </div>
        <h2>{post.title}</h2>
        {#if post.excerpt}<p class="muted">{post.excerpt}</p>{/if}
        <span class="more small">{$t('news.readMore')} →</span>
      </button>
    {/each}
  </div>
{/if}

<style>
  header {
    margin-bottom: 22px;
    align-items: flex-end;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 820px;
  }

  .post {
    display: block;
    width: 100%;
    text-align: left;
    cursor: pointer;
    transition: border-color 0.15s;
  }

  .post:hover:not(:disabled) {
    border-color: var(--accent);
    background: var(--surface);
  }

  .meta {
    margin-bottom: 8px;
    flex-wrap: wrap;
  }

  h2 {
    margin-bottom: 4px;
  }

  .more {
    display: inline-block;
    margin-top: 10px;
    color: var(--accent-hover);
    font-weight: 600;
  }

  .card p {
    margin-bottom: 0;
  }
  @container (max-width: 520px) {
    header > button {
      flex: 1 1 auto;
    }
  }
</style>

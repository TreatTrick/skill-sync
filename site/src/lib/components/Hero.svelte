<script lang="ts">
  import { base } from '$app/paths'
  import { onMount } from 'svelte'
  import { i18n } from '../i18n.svelte'
  import { LATEST_RELEASE_URL, REPO_URL } from '../links'

  const tools = [
    'Claude Code',
    'Codex',
    'Cursor',
    'Gemini CLI',
    'Antigravity',
    'Windsurf',
    'OpenCode',
  ]

  let showcaseVideo = $state<HTMLVideoElement>()
  const showcaseVideoSrc = $derived(
    `${base}/video/${i18n.locale === 'zh' ? 'skillSyncChinese.mp4' : 'skillSyncEnglish.mp4'}`,
  )

  onMount(() => {
    if (showcaseVideo) showcaseVideo.src = showcaseVideoSrc
  })
</script>

<section class="relative overflow-hidden">
  <div class="mx-auto max-w-6xl px-4 py-14 text-center sm:px-6 sm:py-20">
    <img
      src={`${base}/icon.png`}
      alt="Skill Sync"
      class="mx-auto h-18 w-18 rounded-2xl shadow-md"
    />
    <p
      class="mt-5 inline-flex items-center rounded-full border border-primary-border bg-primary-muted px-3.5 py-1 text-xs font-medium text-primary-muted-foreground"
    >
      {i18n.t('hero.badge')}
    </p>
    <h1
      class="mx-auto mt-5 max-w-3xl text-4xl font-bold tracking-tight text-strong-foreground sm:text-5xl"
    >
      {i18n.t('hero.title')}
    </h1>
    <p
      class="mx-auto mt-4 max-w-2xl text-base leading-relaxed text-muted-foreground sm:text-lg"
    >
      {i18n.t('hero.subtitle')}
    </p>
    <div
      class="mt-7 flex flex-col items-center justify-center gap-3 sm:flex-row"
    >
      <a
        href={LATEST_RELEASE_URL}
        class="inline-flex h-11 items-center justify-center rounded-md bg-primary px-6 text-sm font-semibold text-primary-foreground shadow-sm transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        {i18n.t('hero.cta.download')}
      </a>
      <a
        href={REPO_URL}
        class="inline-flex h-11 items-center justify-center rounded-md border border-border bg-surface px-6 text-sm font-semibold text-foreground transition-colors hover:bg-surface-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        {i18n.t('hero.cta.github')}
      </a>
    </div>
    <p class="mt-4 text-xs text-muted-foreground">
      {i18n.t('hero.platforms')}
    </p>

    <div class="mx-auto mt-8 flex max-w-3xl flex-wrap items-center justify-center gap-2">
      <span class="mr-1 text-xs font-medium text-muted-foreground">
        {i18n.t('hero.toolsLabel')}
      </span>
      {#each tools as tool (tool)}
        <span
          class="rounded-full border border-border bg-surface px-2.5 py-0.5 text-xs font-medium text-foreground"
        >
          {tool}
        </span>
      {/each}
    </div>

    <div
      class="mx-auto mt-9 max-w-5xl overflow-hidden rounded-xl border border-border bg-surface shadow-lg"
    >
      {#key i18n.locale}
        <video
          bind:this={showcaseVideo}
          class="aspect-[16/10] w-full object-contain"
          src={showcaseVideoSrc}
          autoplay
          muted
          loop
          playsinline
          aria-label={i18n.t('showcase.aria')}
        ></video>
      {/key}
    </div>
    <p class="mt-3 text-xs text-muted-foreground">{i18n.t('showcase.caption')}</p>
  </div>
</section>

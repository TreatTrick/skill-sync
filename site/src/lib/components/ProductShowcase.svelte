<script lang="ts">
  import { base } from '$app/paths'
  import { Check } from '@lucide/svelte'
  import { i18n } from '../i18n.svelte'

  const suffix = $derived(i18n.locale === 'zh' ? 'zh' : 'en')

  const items = $derived([
    {
      id: 'symlinks',
      reverse: false,
      image: `${base}/images/symlinks-${suffix}.png`,
      alt: i18n.t('visual.symlinks.alt'),
      badge: i18n.t('visual.symlinks.badge'),
      title: i18n.t('visual.symlinks.title'),
      desc: i18n.t('visual.symlinks.desc'),
      bullets: [
        i18n.t('visual.symlinks.b1'),
        i18n.t('visual.symlinks.b2'),
        i18n.t('visual.symlinks.b3'),
      ],
    },
    {
      id: 'sync',
      reverse: true,
      image: `${base}/images/sync-${suffix}.png`,
      alt: i18n.t('visual.sync.alt'),
      badge: i18n.t('visual.sync.badge'),
      title: i18n.t('visual.sync.title'),
      desc: i18n.t('visual.sync.desc'),
      bullets: [
        i18n.t('visual.sync.b1'),
        i18n.t('visual.sync.b2'),
        i18n.t('visual.sync.b3'),
      ],
    },
  ])
</script>

<section class="border-t border-border">
  <div class="mx-auto max-w-6xl px-4 py-16 sm:px-6 sm:py-20">
    <h2
      class="text-center text-3xl font-bold tracking-tight text-strong-foreground"
    >
      {i18n.t('visual.title')}
    </h2>
    <p class="mx-auto mt-3 max-w-2xl text-center text-muted-foreground">
      {i18n.t('visual.subtitle')}
    </p>

    <div class="mt-14 space-y-16">
      {#each items as item (item.id)}
        <div class="grid items-center gap-8 lg:grid-cols-12 lg:gap-10">
          <div
            class={item.reverse
              ? 'lg:col-span-5 lg:order-2'
              : 'lg:col-span-5'}
          >
            <span
              class="inline-flex items-center rounded-full border border-primary-border bg-primary-muted px-3 py-1 text-xs font-medium text-primary-muted-foreground"
            >
              {item.badge}
            </span>
            <h3
              class="mt-4 text-2xl font-bold tracking-tight text-strong-foreground"
            >
              {item.title}
            </h3>
            <p class="mt-3 text-sm leading-relaxed text-muted-foreground sm:text-base">
              {item.desc}
            </p>
            <ul class="mt-5 space-y-2.5 text-sm text-foreground">
              {#each item.bullets as bullet (bullet)}
                <li class="flex items-start gap-2.5">
                  <span
                    class="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-primary-muted text-primary"
                  >
                    <Check class="h-3.5 w-3.5" />
                  </span>
                  <span>{bullet}</span>
                </li>
              {/each}
            </ul>
          </div>

          <div
            class={item.reverse
              ? 'lg:col-span-7 lg:order-1'
              : 'lg:col-span-7'}
          >
            <div
              class="overflow-hidden rounded-xl border border-border bg-surface shadow-lg"
            >
              <img
                src={item.image}
                alt={item.alt}
                class="block w-full"
                loading="lazy"
              />
            </div>
          </div>
        </div>
      {/each}
    </div>
  </div>
</section>

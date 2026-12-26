<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { i18n } from '#lib/i18n/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
</script>

<svelte:head>
	<title>{page.status} · ActaTempus</title>
</svelte:head>

<div class="flex min-h-[50vh] flex-col items-center justify-center gap-3 p-6 text-center">
	<p class="text-3xl font-semibold tabular-nums">{page.status}</p>
	<p class="text-muted-foreground">{page.error?.message}</p>
	<Button variant="outline" href={resolve('/(app)')}>{i18n.t('common.back')}</Button>
</div>

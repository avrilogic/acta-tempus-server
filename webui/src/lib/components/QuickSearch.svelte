<script lang="ts">
	import { resolve } from '$app/paths';
	import { goto } from '$app/navigation';
	import { stopwatch } from '#lib/stopwatch.svelte.js';
	import type { Customer, Project } from '#lib/types.js';
	import { i18n } from '#lib/i18n/index.js';
	import { noFill } from '#lib/no-fill.js';

	type NavItem = { kind: 'nav'; id: string; label: string; sub: string };
	type ProjectItem = { kind: 'project'; id: string; project: Project; customer: Customer | null };
	type CustomerItem = { kind: 'customer'; id: string; customer: Customer; projectCount: number };
	type ResultItem = NavItem | ProjectItem | CustomerItem;

	let {
		open = $bindable(false),
		projects = [],
		customers = [],
		orgName = i18n.t('common.internal'),
		onNewEntry
	}: {
		open?: boolean;
		projects?: Project[];
		customers?: Customer[];
		orgName?: string;
		onNewEntry: (projectId?: string) => void;
	} = $props();

	let query = $state('');
	let activeIndex = $state(0);
	let inputEl = $state<HTMLInputElement | null>(null);
	let customerFilterId = $state<string | null>(null);

	const navItems = $derived<NavItem[]>([
		{
			kind: 'nav',
			id: 'nav-today',
			label: i18n.t('quickSearch.nav.today'),
			sub: i18n.t('quickSearch.nav.todaySub')
		},
		{
			kind: 'nav',
			id: 'nav-week',
			label: i18n.t('quickSearch.nav.time'),
			sub: i18n.t('quickSearch.nav.timeSub')
		},
		{
			kind: 'nav',
			id: 'nav-projects',
			label: i18n.t('quickSearch.nav.projects'),
			sub: i18n.t('quickSearch.nav.projectsSub')
		},
		{
			kind: 'nav',
			id: 'nav-new',
			label: i18n.t('quickSearch.nav.newEntry'),
			sub: i18n.t('quickSearch.nav.newEntrySub')
		}
	]);

	function customerForProject(p: Project): Customer | null {
		return p.customerId ? (customers.find((c) => c.id === p.customerId) ?? null) : null;
	}

	function matchesQuery(text: string, q: string) {
		return text.toLowerCase().includes(q);
	}

	const results = $derived.by((): ResultItem[] => {
		const q = query.trim().toLowerCase();
		const items: ResultItem[] = [];

		if (!q) {
			items.push(...navItems);
			const recent = (
				customerFilterId ? projects.filter((p) => p.customerId === customerFilterId) : projects
			).slice(0, 6);
			for (const p of recent) {
				items.push({
					kind: 'project',
					id: `p-${p.id}`,
					project: p,
					customer: customerForProject(p)
				});
			}
			return items;
		}

		const matchedCustomers = customers.filter(
			(c) => matchesQuery(c.name, q) || matchesQuery(c.shortName, q) || matchesQuery(c.city, q)
		);
		for (const c of matchedCustomers.slice(0, 3)) {
			const count = projects.filter((p) => p.customerId === c.id).length;
			items.push({ kind: 'customer', id: `c-${c.id}`, customer: c, projectCount: count });
		}

		const projectPool = customerFilterId
			? projects.filter((p) => p.customerId === customerFilterId)
			: projects;

		for (const p of projectPool) {
			const cust = customerForProject(p);
			const custName = cust?.name ?? orgName;
			if (matchesQuery(p.title, q) || matchesQuery(custName, q)) {
				items.push({ kind: 'project', id: `p-${p.id}`, project: p, customer: cust });
			}
		}

		return items.slice(0, 20);
	});

	const activeItem = $derived(results[activeIndex] ?? null);

	const footerHint = $derived.by(() => {
		if (!activeItem) return i18n.t('quickSearch.footer.navigate');
		if (activeItem.kind === 'project') return i18n.t('quickSearch.footer.project');
		if (activeItem.kind === 'customer') return i18n.t('quickSearch.footer.customer');
		if (activeItem.id === 'nav-new') return i18n.t('quickSearch.footer.newEntry');
		return i18n.t('quickSearch.footer.open');
	});

	function close() {
		open = false;
		query = '';
		customerFilterId = null;
		activeIndex = 0;
	}

	function openPalette() {
		open = true;
		customerFilterId = null;
		activeIndex = 0;
	}

	function activate(item: ResultItem) {
		switch (item.kind) {
			case 'nav':
				close();
				if (item.id === 'nav-today') goto(resolve('/(app)'));
				else if (item.id === 'nav-week') goto(resolve('/(app)/time'));
				else if (item.id === 'nav-projects') goto(resolve('/(app)/projects'));
				else if (item.id === 'nav-new') onNewEntry();
				break;
			case 'project':
				close();
				goto(resolve('/(app)/projects/[id]', { id: String(item.project.id) }));
				break;
			case 'customer':
				customerFilterId = item.customer.id;
				query = item.customer.name;
				activeIndex = 0;
				break;
		}
	}

	function bookForActive() {
		const item = activeItem;
		if (!item) return;
		if (item.kind === 'project') {
			close();
			onNewEntry(item.project.id);
			return;
		}
	}

	function timerForActive() {
		const item = activeItem;
		if (item?.kind !== 'project') return;
		stopwatch.setMeta({ projectId: item.project.id });
		close();
		goto(resolve('/(app)'));
	}

	function onKeydown(e: KeyboardEvent) {
		if ((e.metaKey || e.ctrlKey) && e.key === 'k') {
			e.preventDefault();
			if (open) close();
			else openPalette();
			return;
		}
		if (!open) return;

		if (e.key === 'Escape') {
			e.preventDefault();
			if (customerFilterId && query) {
				customerFilterId = null;
				query = '';
				activeIndex = 0;
			} else {
				close();
			}
			return;
		}

		if (e.key === 'ArrowDown') {
			e.preventDefault();
			activeIndex = Math.min(activeIndex + 1, Math.max(0, results.length - 1));
			return;
		}
		if (e.key === 'ArrowUp') {
			e.preventDefault();
			activeIndex = Math.max(activeIndex - 1, 0);
			return;
		}
		if (e.key === 'Enter' && activeItem) {
			e.preventDefault();
			activate(activeItem);
			return;
		}
		if (e.key === 'b' || e.key === 'B') {
			bookForActive();
			return;
		}
		if (e.key === 't' || e.key === 'T') {
			timerForActive();
		}
	}

	$effect(() => {
		if (!open) return;
		const id = requestAnimationFrame(() => inputEl?.focus());
		return () => cancelAnimationFrame(id);
	});

	$effect(() => {
		void query;
		void customerFilterId;
		activeIndex = 0;
	});

	$effect(() => {
		if (typeof window === 'undefined') return;
		window.addEventListener('keydown', onKeydown);
		return () => window.removeEventListener('keydown', onKeydown);
	});

	const modKey = $derived(
		typeof navigator !== 'undefined' && /Mac/i.test(navigator.platform) ? '⌘' : 'Ctrl'
	);
</script>

<!-- Topbar trigger -->
<button
	type="button"
	class={['search', { 'search--open': open }]}
	onclick={openPalette}
	aria-label={i18n.t('quickSearch.open')}
	title="{i18n.t('quickSearch.title')} ({modKey}K)"
>
	<svg
		class="search__icon"
		width="16"
		height="16"
		viewBox="0 0 24 24"
		fill="none"
		stroke="currentColor"
		stroke-width="2"
	>
		<circle cx="11" cy="11" r="8" /><path d="m21 21-4.35-4.35" />
	</svg>
	<span class="search__placeholder">{i18n.t('quickSearch.placeholder')}</span>
	<kbd class="search__kbd">{modKey}K</kbd>
</button>

{#if open}
	<div
		class="quick-search__backdrop"
		onclick={(e) => e.target === e.currentTarget && close()}
		role="presentation"
	>
		<div
			class="quick-search"
			role="dialog"
			aria-modal="true"
			aria-label={i18n.t('quickSearch.title')}
		>
			<div class="quick-search__input-wrap">
				<svg
					width="16"
					height="16"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
				>
					<circle cx="11" cy="11" r="8" /><path d="m21 21-4.35-4.35" />
				</svg>
				<input
					bind:this={inputEl}
					bind:value={query}
					placeholder={i18n.t('quickSearch.placeholder')}
					class="quick-search__input"
					spellcheck="false"
					{...noFill()}
				/>
				{#if customerFilterId}
					<button
						type="button"
						class="quick-search__filter-chip"
						onclick={() => {
							customerFilterId = null;
							query = '';
						}}
					>
						Filter ×
					</button>
				{/if}
				<kbd class="quick-search__esc">Esc</kbd>
			</div>

			<div class="quick-search__results" role="listbox">
				{#if results.length === 0}
					<div class="quick-search__empty">{i18n.t('quickSearch.empty', { query })}</div>
				{:else}
					{#each results as item, i (item.id)}
						{const active = $derived(i === activeIndex)}
						{#if item.kind === 'nav'}
							<button
								type="button"
								class={['quick-search__item', { active }]}
								role="option"
								aria-selected={active}
								onclick={() => activate(item)}
								onmouseenter={() => (activeIndex = i)}
							>
								<span class="quick-search__icon quick-search__icon--nav">
									{#if item.id === 'nav-new'}
										<svg
											width="14"
											height="14"
											viewBox="0 0 24 24"
											fill="none"
											stroke="currentColor"
											stroke-width="2"
										>
											<line x1="12" y1="5" x2="12" y2="19" /><line x1="5" y1="12" x2="19" y2="12" />
										</svg>
									{:else}
										<svg
											width="14"
											height="14"
											viewBox="0 0 24 24"
											fill="none"
											stroke="currentColor"
											stroke-width="2"
										>
											<path d="M3 9l9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
										</svg>
									{/if}
								</span>
								<span class="quick-search__label">
									<span class="quick-search__title">{item.label}</span>
									<span class="quick-search__sub">{item.sub}</span>
								</span>
							</button>
						{:else if item.kind === 'customer'}
							<button
								type="button"
								class={['quick-search__item', { active }]}
								role="option"
								aria-selected={active}
								onclick={() => activate(item)}
								onmouseenter={() => (activeIndex = i)}
							>
								<div class="avatar-box sm" style="background:{item.customer.color}">
									{item.customer.initials}
								</div>
								<span class="quick-search__label">
									<span class="quick-search__title">{item.customer.name}</span>
									<span class="quick-search__sub">
										{item.customer.city} · {i18n.t(
											item.projectCount === 1 ? 'projects.countOne' : 'projects.countMany',
											{ n: item.projectCount }
										)}
									</span>
								</span>
								<span class="quick-search__badge">{i18n.t('quickSearch.badge.customer')}</span>
							</button>
						{:else if item.kind === 'project'}
							{const c = $derived(item.customer ?? { color: '#2B6CB0', initials: 'IN' })}
							<button
								type="button"
								class={['quick-search__item', { active }]}
								role="option"
								aria-selected={active}
								onclick={() => activate(item)}
								onmouseenter={() => (activeIndex = i)}
							>
								<div class="avatar-box sm" style="background:{c.color}">{c.initials}</div>
								<span class="quick-search__label">
									<span class="quick-search__title">{item.project.title}</span>
									<span class="quick-search__sub">{item.customer?.name ?? orgName}</span>
								</span>
							</button>
						{/if}
					{/each}
				{/if}
			</div>

			<div class="quick-search__footer">{footerHint}</div>
		</div>
	</div>
{/if}

<script lang="ts">
	import { i18n } from '#lib/i18n/index.js';
	import { stopwatch } from '#lib/stopwatch.svelte.js';

	let stream = $state<MediaStream | null>(null);
	let intervalId = $state<ReturnType<typeof setInterval> | null>(null);
	let capturing = $state(false);
	let captureCount = $state(0);
	let lastCapturedAt = $state<Date | null>(null);
	let intervalMin = $state(5);
	let showMenu = $state(false);
	let status = $state<'idle' | 'capturing' | 'error'>('idle');
	let errorMsg = $state('');

	const INTERVAL_OPTIONS = [2, 5, 10, 15];

	async function startCapture() {
		showMenu = false;
		try {
			stream = await navigator.mediaDevices.getDisplayMedia({
				video: { frameRate: 1 },
				audio: false
			});
			stream.getVideoTracks()[0].addEventListener('ended', stopCapture);

			capturing = true;
			status = 'capturing';
			captureCount = 0;

			await captureFrame();
			intervalId = setInterval(captureFrame, intervalMin * 60 * 1000);
		} catch (e) {
			// A caught value is unknown — anything can be thrown, not just an
			// Error. NotAllowedError means the user declined screen sharing;
			// that is not an error state.
			const err = e instanceof Error ? e : null;
			if (err?.name !== 'NotAllowedError') {
				status = 'error';
				errorMsg = err?.message ?? i18n.t('screenshots.capture.unknownError');
			}
		}
	}

	async function captureFrame() {
		if (!stream) return;

		const video = document.createElement('video');
		video.srcObject = stream;
		video.muted = true;
		await video.play();

		const canvas = document.createElement('canvas');
		canvas.width = video.videoWidth;
		canvas.height = video.videoHeight;
		canvas.getContext('2d')!.drawImage(video, 0, 0);
		video.pause();
		video.srcObject = null;

		const blob = await new Promise<Blob>((res) =>
			canvas.toBlob((b) => res(b!), 'image/jpeg', 0.75)
		);

		const fd = new FormData();
		fd.append('file', blob, 'screenshot.jpg');
		fd.append('width', String(canvas.width));
		fd.append('height', String(canvas.height));
		if (stopwatch.projectId) fd.append('projectId', stopwatch.projectId);

		try {
			const r = await fetch('/api/screenshots', { method: 'POST', body: fd });
			if (r.ok) {
				captureCount++;
				lastCapturedAt = new Date();
			}
		} catch {
			// silent — keep capturing
		}
	}

	function stopCapture() {
		if (intervalId) {
			clearInterval(intervalId);
			intervalId = null;
		}
		stream?.getTracks().forEach((t) => t.stop());
		stream = null;
		capturing = false;
		status = 'idle';
	}

	const recAriaLabel = $derived(
		lastCapturedAt
			? i18n.t('screenshots.capture.runningLast', {
					n: captureCount,
					time: i18n.formatTime(lastCapturedAt)
				})
			: i18n.t('screenshots.capture.running', { n: captureCount })
	);
</script>

<div class="scrcap">
	{#if !capturing}
		<button
			type="button"
			class="scrcap__btn"
			title={i18n.t('screenshots.capture.start')}
			aria-label={i18n.t('screenshots.capture.start')}
			aria-expanded={showMenu}
			onclick={() => (showMenu = !showMenu)}
		>
			<svg
				class="scrcap__icon"
				width="16"
				height="16"
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="2"
				aria-hidden="true"
			>
				<rect x="2" y="3" width="20" height="14" rx="2" />
				<path d="M8 21h8M12 17v4" />
			</svg>
		</button>
	{:else}
		<button
			type="button"
			class="scrcap__btn scrcap__btn--rec"
			title={i18n.t('screenshots.capture.stop')}
			aria-label={recAriaLabel}
			onclick={stopCapture}
		>
			<span class="scrcap__rec-ring" aria-hidden="true">
				<span class="scrcap__rec-dot"></span>
			</span>
			<span class="scrcap__rec-label">REC</span>
			<span class="scrcap__rec-count">{captureCount}</span>
		</button>
	{/if}

	{#if showMenu}
		<div class="scrcap__backdrop" role="presentation" onclick={() => (showMenu = false)}></div>
		<div class="scrcap__menu picker" role="dialog" aria-label={i18n.t('screenshots.capture.setup')}>
			<div class="scrcap__menu-title">{i18n.t('screenshots.capture.title')}</div>
			<p class="scrcap__menu-hint">{i18n.t('screenshots.capture.interval')}</p>
			<div class="scrcap__intervals">
				{#each INTERVAL_OPTIONS as m (m)}
					<button
						type="button"
						class={['scrcap__interval', { 'scrcap__interval--active': intervalMin === m }]}
						onclick={() => (intervalMin = m)}
					>
						{m} min
					</button>
				{/each}
			</div>
			<button type="button" class="btn btn--primary scrcap__start" onclick={startCapture}>
				<span class="scrcap__start-rec" aria-hidden="true"></span>
				{i18n.t('screenshots.capture.share')}
			</button>
			{#if status === 'error'}
				<p class="scrcap__error">{errorMsg}</p>
			{/if}
		</div>
	{/if}
</div>

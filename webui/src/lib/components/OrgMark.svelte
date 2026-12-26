<!-- The logo of an organisation before the sign-in, or its first letter. -->
<script lang="ts">
	import type { Door } from '#lib/calls/session.js';

	let { door }: { door: Door } = $props();
</script>

{#if door.logo}
	<!-- Most logos are made for paper. -->
	<span class="logo"><img src={door.logo} alt="" /></span>
{:else}
	<span class="letter" style:background={door.color}>{door.name.slice(0, 1).toUpperCase()}</span>
{/if}

<style>
	.logo {
		display: inline-flex;
		max-width: 100%;
		padding: 8px 12px;
		border-radius: 8px;
		background: #fff;
	}
	.logo img {
		display: block;
		max-width: 100%;
		max-height: 44px;
	}
	.letter {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 44px;
		height: 44px;
		border-radius: 10px;
		color: #fff;
		font-size: 20px;
		font-weight: 700;
	}
</style>

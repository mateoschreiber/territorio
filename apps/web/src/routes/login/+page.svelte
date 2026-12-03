<script lang="ts">
	import { goto } from '$app/navigation';
	import { Lock, AlertCircle } from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';

	let login = $state('');
	let password = $state('');
	let submitting = $state(false);
	let errorMessage = $state('');

	async function handleSubmit(event: SubmitEvent) {
		event.preventDefault();
		errorMessage = '';
		if (!login.trim() || !password) {
			errorMessage = 'Ingresa tu usuario y contraseña.';
			return;
		}

		submitting = true;
		try {
			const res = await api.auth.login(login.trim(), password);
			await session.setAuthenticated(res.user);
			goto('/', { replaceState: true });
		} catch (err) {
			if (err instanceof ApiClientError) {
				errorMessage = err.message;
			} else {
				errorMessage = 'No se pudo iniciar sesión. Intenta nuevamente.';
			}
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head>
	<title>Iniciar sesión · Territorio</title>
</svelte:head>

<div class="flex min-h-dvh flex-col items-center justify-center bg-canvas px-4 py-8">
	<div class="w-full max-w-sm">
		<div class="mb-6 flex flex-col items-center text-center">
			<img src="/icons/icon.svg" alt="" class="mb-3 h-14 w-14 rounded-2xl shadow-sm" />
			<h1 class="text-2xl font-semibold tracking-tight text-ink">Territorio</h1>
			<p class="mt-1 text-sm text-ink-muted">
				Investigación territorial y codiseño participativo
			</p>
		</div>

		<section
			aria-labelledby="login-heading"
			class="rounded-xl border border-border bg-surface p-5 shadow-xs sm:p-6"
		>
			<div class="mb-5 flex items-center gap-2">
				<Lock class="h-4 w-4 text-brand" aria-hidden="true" />
				<h2 id="login-heading" class="text-base font-semibold text-ink">Acceso privado del equipo</h2>
			</div>

			{#if errorMessage}
				<div
					role="alert"
					class="mb-4 flex items-start gap-2.5 rounded-lg border border-danger-border bg-danger-soft px-3.5 py-3 text-sm text-danger"
				>
					<AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
					<span>{errorMessage}</span>
				</div>
			{/if}

			<form onsubmit={handleSubmit} class="space-y-4" novalidate>
				<div>
					<label for="login-input" class="mb-1.5 block text-sm font-medium text-ink">
						Usuario
					</label>
					<input
						id="login-input"
						type="text"
						bind:value={login}
						autocomplete="username"
						autocapitalize="none"
						spellcheck="false"
						required
						disabled={submitting}
						placeholder="ej. admin"
						class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink placeholder:text-ink-subtle/70 focus:border-brand focus:bg-surface"
					/>
				</div>

				<div>
					<label for="password-input" class="mb-1.5 block text-sm font-medium text-ink">
						Contraseña
					</label>
					<input
						id="password-input"
						type="password"
						bind:value={password}
						autocomplete="current-password"
						required
						disabled={submitting}
						class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
					/>
				</div>

				<button
					type="submit"
					disabled={submitting}
					class="touch-target mt-2 flex w-full items-center justify-center rounded-lg bg-brand px-4 text-sm font-semibold text-white transition hover:bg-brand-hover disabled:cursor-not-allowed disabled:opacity-60"
				>
					{submitting ? 'Ingresando…' : 'Iniciar sesión'}
				</button>
			</form>
		</section>

		<p class="mt-5 text-center text-xs leading-relaxed text-ink-muted">
			Plataforma sin registro público. Las cuentas de facilitadores y administradores son gestionadas
			exclusivamente por el equipo administrador.
		</p>
	</div>
</div>

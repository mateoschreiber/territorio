<script lang="ts">
	import { goto } from '$app/navigation';
	import { Lock, AlertCircle, Eye, EyeOff } from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';

	let login = $state('');
	let password = $state('');
	let showPassword = $state(false);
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
		<div class="mb-7 flex flex-col items-center text-center">
			<img src="/icons/icon.svg" alt="" class="mb-3 h-14 w-14 rounded-2xl shadow-(--shadow-sm)" />
			<h1 class="font-display text-2xl font-bold tracking-tight text-ink">Territorio</h1>
			<p class="mt-1 text-sm text-ink-muted">
				Codiseño participativo y relevamiento territorial
			</p>
		</div>

		<section
			aria-labelledby="login-heading"
			class="rounded-2xl border border-border bg-surface p-6 shadow-(--shadow-sm)"
		>
			<div class="mb-5 flex items-center gap-2">
				<Lock class="h-4 w-4 text-brand" aria-hidden="true" />
				<h2 id="login-heading" class="font-display text-base font-bold text-ink">
					Acceso del equipo
				</h2>
			</div>

			{#if errorMessage}
				<div
					role="alert"
					class="mb-4 flex items-start gap-2.5 rounded-xl border border-danger-border bg-danger-soft px-3.5 py-3 text-sm text-danger"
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
						autocorrect="off"
						spellcheck="false"
						enterkeyhint="next"
						required
						disabled={submitting}
						class="touch-target w-full rounded-xl border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
					/>
				</div>

				<div>
					<label for="password-input" class="mb-1.5 block text-sm font-medium text-ink">
						Contraseña
					</label>
					<div class="relative">
						<input
							id="password-input"
							type={showPassword ? 'text' : 'password'}
							bind:value={password}
							autocomplete="current-password"
							enterkeyhint="done"
							required
							disabled={submitting}
							class="touch-target w-full rounded-xl border border-border bg-canvas pr-11 pl-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
						/>
						<button
							type="button"
							onclick={() => (showPassword = !showPassword)}
							aria-pressed={showPassword}
							aria-label={showPassword ? 'Ocultar contraseña' : 'Mostrar contraseña'}
							class="absolute top-1/2 right-1.5 inline-flex h-9 w-9 -translate-y-1/2 items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle hover:text-ink"
						>
							{#if showPassword}
								<EyeOff class="h-4 w-4" aria-hidden="true" />
							{:else}
								<Eye class="h-4 w-4" aria-hidden="true" />
							{/if}
						</button>
					</div>
				</div>

				<button
					type="submit"
					disabled={submitting}
					class="touch-target mt-2 flex w-full items-center justify-center rounded-xl bg-brand px-4 text-sm font-semibold text-white shadow-(--shadow-xs) transition hover:bg-brand-hover disabled:cursor-not-allowed disabled:opacity-60"
				>
					{submitting ? 'Ingresando…' : 'Iniciar sesión'}
				</button>
			</form>
		</section>

		<p class="mt-5 text-center text-xs text-ink-subtle">
			Plataforma privada gestionada por el equipo administrador.
		</p>
	</div>
</div>

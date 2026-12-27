import {
	createECDH,
	createHash,
	createPrivateKey,
	createPublicKey,
	randomBytes,
	sign
} from 'node:crypto';
import { createServer } from 'node:http';

/** The same values as in playwright.config.ts. */
const PORT = 4198;
const ISSUER = `http://localhost:${PORT}`;

/** The same in every worker: the program remembers the keys of a provider. */
function key() {
	const secret = createHash('sha256').update('acta e2e').digest();
	const curve = createECDH('prime256v1');
	curve.setPrivateKey(secret);
	const point = curve.getPublicKey();
	const jwk = {
		kty: 'EC',
		crv: 'P-256',
		x: point.subarray(1, 33).toString('base64url'),
		y: point.subarray(33).toString('base64url'),
		d: secret.toString('base64url')
	};
	return createPrivateKey({ key: jwk, format: 'jwk' });
}
const privateKey = key();
const publicKey = createPublicKey(privateKey);

/**
 * An OpenID Connect provider on this machine: whoever comes to its page is
 * signed in at once as the person of `comes`; `null` is somebody who cancels.
 */
export async function startProvider() {
	const codes = new Map<string, URLSearchParams>();
	let person: { sub: string; email: string; name: string } | null = null;

	const part = (value: unknown) => Buffer.from(JSON.stringify(value)).toString('base64url');
	const token = (asked: URLSearchParams) => {
		const now = Math.floor(Date.now() / 1000);
		const claims = {
			iss: ISSUER,
			aud: asked.get('client_id'),
			nonce: asked.get('nonce'),
			iat: now,
			auth_time: now,
			exp: now + 120,
			email_verified: true,
			...person
		};
		const text = `${part({ alg: 'ES256', kid: 'k1' })}.${part(claims)}`;
		const signature = sign('sha256', Buffer.from(text), {
			key: privateKey,
			dsaEncoding: 'ieee-p1363'
		});
		return `${text}.${signature.toString('base64url')}`;
	};

	const server = createServer(async (req, res) => {
		const url = new URL(req.url!, ISSUER);
		const say = (status: number, body: unknown) =>
			res.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(body));
		if (url.pathname === '/.well-known/openid-configuration')
			return say(200, {
				issuer: ISSUER,
				authorization_endpoint: `${ISSUER}/authorize`,
				token_endpoint: `${ISSUER}/token`,
				jwks_uri: `${ISSUER}/keys`,
				response_types_supported: ['code'],
				id_token_signing_alg_values_supported: ['ES256'],
				token_endpoint_auth_methods_supported: ['client_secret_basic']
			});
		if (url.pathname === '/keys')
			return say(200, { keys: [{ ...publicKey.export({ format: 'jwk' }), kid: 'k1' }] });
		if (url.pathname === '/authorize') {
			const back = new URL(url.searchParams.get('redirect_uri')!);
			back.searchParams.set('state', url.searchParams.get('state')!);
			if (person) {
				const code = randomBytes(16).toString('hex');
				codes.set(code, url.searchParams);
				back.searchParams.set('code', code);
			} else back.searchParams.set('error', 'access_denied');
			return res.writeHead(303, { location: back.href }).end();
		}
		if (url.pathname === '/token') {
			let body = '';
			for await (const chunk of req) body += chunk;
			const form = new URLSearchParams(body);
			const asked = codes.get(form.get('code')!);
			codes.delete(form.get('code')!);
			const proof = createHash('sha256').update(form.get('code_verifier')!).digest('base64url');
			if (!asked || asked.get('code_challenge') !== proof)
				return say(400, { error: 'invalid_grant' });
			return say(200, { access_token: 'at', token_type: 'Bearer', id_token: token(asked) });
		}
		return say(404, {});
	});
	await new Promise<void>((done) => server.listen(PORT, done));
	return {
		comes: (who: typeof person) => (person = who),
		stop: () => {
			server.closeAllConnections();
			return new Promise((done) => server.close(done));
		}
	};
}

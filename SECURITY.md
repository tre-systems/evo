# Security policy

Report vulnerabilities privately through
[GitHub Security Advisories](https://github.com/tre-systems/evo/security/advisories/new), with the steps to reproduce
the problem and its likely impact. Please keep the details out of public issues.

The supported version is the current `main` branch, which is what [evo.tre.systems](https://evo.tre.systems) runs.

Evo runs entirely in the browser, with no accounts and no server of its own. Bookmarked worlds stay in the browser that
made them. The live site counts visits with Cloudflare Web Analytics and sends error reports to Sentry;
[docs/DEPLOYMENT.md](docs/DEPLOYMENT.md#error-reporting) lists what a report holds.

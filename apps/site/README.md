# Your MDT website

This folder is a standalone website repository. The only publishing inputs are the signed public data in `site-data/` and this editable template. Keep your private MDT library outside this folder.

## GitHub Pages

1. Push this folder, including `.github/workflows/pages.yml`, to the main branch of a dedicated GitHub repository. GitHub Free supports Pages on public repositories. Anyone can read the files and history in a public repository.
2. In Settings → Pages select GitHub Actions. Run Personal website from Actions if the first push preceded setup. The workflow publishes only `dist/`. The Pages URL supplies the base address when the website address in MDT is blank.
3. To use a personal domain, add it under Settings → Pages and follow GitHub’s DNS checks. Keep your existing Bluesky handle record. Only connect a domain when you are ready to serve this site there.
4. Export into this same folder and commit and push `site-data/` to update your profile, recommendations, or snapshot. Changes to the template survive re-export. Git history can retain previous public copies, including withdrawn posts.

**Snapshot** builds entirely from your export. **Scheduled** builds on push, manual dispatch and twice hourly, using public posts already cached on your tracker. Enable public caching in MDT first. For a different tracker, add the `MDT_TRACKER` Actions repository variable with its HTTPS origin. The schedule is approximate. A failed build leaves the last successful deployment in place.

## Local preview

Use Node 24 or newer. Run `npm ci --ignore-scripts`, then `npm run build`. Serve the snapshot with `python3 -m http.server 3000 --directory dist`. To preview the Node handler, run `npm start` and open http://localhost:3000.

## Live hosting

Export with Live selected. Set the canonical HTTPS address in MDT or set `SITE_URL` on your host. Enable public caching on your tracker. The default is https://tracker.mdt.sh. Set `MDT_TRACKER` to your own HTTPS tracker origin if needed. On a host that supports a health check, use `/latest.json`. No signing keys or tracker write credentials belong on the server.

- **Railway** — connect the exported repository as a Node service, use Node 24, run `npm start` and generate a domain.
- **Vercel** — import the repository with the Other preset and Node 24. The included function serves the site. Vercel's function size and response limits apply to attached media.
- **VPS** — run `npm ci --ignore-scripts` and `HOST=127.0.0.1 PORT=3000 npm start` behind an HTTPS reverse proxy. Use a service manager to restart the process.

The live homepage checks for updates every 15 seconds while visible. A process shares a tracker snapshot for 10 seconds. Reading further down the page preserves your place and shows a refresh link. Tracker outages can temporarily interrupt live serving.

## Personalize

The default MDT theme uses the desktop app’s dark palette and self-hosted Inter font. Paper, Night and Studio are also available. Edit `style.css` or `render.mjs` in your site repository. The signed profile and recommendations come from MDT. A recommendation is an introduction by this author. Verify the destination before following a key. Your public site includes up to 200 recent standalone posts and their signed attachments. Snapshots stop at 16 MiB of post data and allow 512 MiB of media. Circle posts, replies, import records, reactions and withdrawals are excluded.

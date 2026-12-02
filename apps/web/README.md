# MDT web client

ProSocial is the default MDT web experience. Open `/#feed` to try three feed rules on five fictional posts, `/#cohere` to trade rounds, or `/reader/` to open a signed MDT post. Existing `/p/<id>` links use the signature-verifying reader.

## Try a fork

1. Change `name` in `site.config.json` to rename the community. Set `defaultFeed` to `friends`, `salon`, or `oakland` to choose its opening feed.
2. Edit `src/feed-rules.js`. Each rule returns a numeric priority. Higher priorities appear first, with time and post ID breaking ties. A rule can supply a tiebreaker for prioritized posts, as Oakland does for deadlines. The rule's description and reason are displayed alongside its results.
3. Use `src/example-posts.js` to change the sample conversations. Their fixed clock keeps comparisons reproducible. The working brief, illustrations, and six Cohere prompts are in `index.html`, `public/art/`, and `src/cohere.js`.

A reader mute applies to that author's posts across the three sample feeds. A host hide applies to one circle and displays the reason with a restore action. Replies, closes, hides, and mutes are session simulations that reset on reload. The salon shows two participants' reasons. Its facilitator policy is an example for discussion. Cohere rounds stay in browser storage and can be compared through a link containing the six answers.

## Run and release

From the repository root, install dependencies with `pnpm install --frozen-lockfile` and run `pnpm dev:web`. Run `pnpm test:web` for the ranking tests. `pnpm build:web` tests and builds the client into `dist-web/`. The tracker image packages that directory alongside the MDT server.

The reader uses the tracker's same-origin `/v1` routes. For a standalone Vercel deployment, the root `vercel.json` serves reader deep links and forwards the public info, post, and media paths to `tracker.mdt.sh`. Point these destinations at your own tracker when operating a separate network.

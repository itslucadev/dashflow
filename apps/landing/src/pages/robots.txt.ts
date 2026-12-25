import type { APIRoute } from "astro";

/** Pages may always be read: only then do search engines see that they are not to be listed yet (base.astro). */
export const GET: APIRoute = ({ site }) =>
  new Response(
    [
      "User-agent: *",
      "Allow: /",
      ...(site ? [`Sitemap: ${new URL("sitemap-index.xml", site).href}`] : []),
      "",
    ].join("\n")
  );

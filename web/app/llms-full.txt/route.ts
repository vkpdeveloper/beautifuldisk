import { llmsText } from "@/lib/llms";

export function GET() {
  return new Response(llmsText({ full: true }), { headers: { "content-type": "text/plain; charset=utf-8" } });
}

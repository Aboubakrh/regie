import { useEffect, useRef, useState } from "react";
import { gateway } from "../../data/gateway";
import { useToast } from "../../ui/feedback";

/** Écran du téléphone en direct. Un clic y agit comme un doigt. */
export function PhoneScreen({ name }: { name: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [live, setLive] = useState(false);
  const toast = useToast();
  useEffect(() => {
    let open = true;
    const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
    const follow = async () => {
      while (open) {
        const bytes = await gateway.filmingPicture().catch(() => null);
        if (!open) return;
        if (!bytes?.byteLength) {
          await wait(40);
          continue;
        }
        const picture = await createImageBitmap(new Blob([bytes], { type: "image/jpeg" })).catch(() => null);
        const target = canvas.current;
        if (!picture || !target) continue;
        if (target.width !== picture.width || target.height !== picture.height) {
          target.width = picture.width;
          target.height = picture.height;
        }
        target.getContext("2d")?.drawImage(picture, 0, 0);
        picture.close();
        setLive(true);
      }
    };
    void follow();
    return () => {
      open = false;
    };
  }, []);
  return (
    <figure className="phone-screen">
      <canvas
        ref={canvas}
        width={270}
        height={585}
        role="img"
        aria-label={`Écran de ${name}`}
        title="Clique pour toucher l’écran du téléphone"
        onClick={(e) => {
          if (!live) return;
          const box = e.currentTarget.getBoundingClientRect();
          gateway
            .filmingTap((e.clientX - box.left) / box.width, (e.clientY - box.top) / box.height, box.width > box.height)
            .catch((error) => toast({ text: String(error), tone: "error" }));
        }}
      />
      <figcaption className="muted">{live ? name : `${name}, l’image arrive`}</figcaption>
    </figure>
  );
}

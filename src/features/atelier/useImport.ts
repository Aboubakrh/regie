import { useEffect, useEffectEvent, useState, type DragEvent } from "react";
import type { DragDropEvent } from "@tauri-apps/api/webview";
import { gateway } from "../../data/gateway";
import type { MediaUrls } from "../../data/hooks";
import { useToast } from "../../ui/feedback";

export interface Upload {
  name: string;
  progress: number;
}

/**
 * Entrée des fichiers d'une vidéo, ou de la bibliothèque commune avec `null` : boîte de dialogue, ou glisser depuis l'explorateur.
 * Le glisser arrive par Tauri sous Linux et par la page sous Windows, où
 * Tauri ne peut pas gérer les deux sortes de glisser à la fois.
 */
export function useImport(contentId: string | null, urls: MediaUrls) {
  const toast = useToast();
  const [over, setOver] = useState(false);
  const [uploads, setUploads] = useState<Upload[]>([]);
  const report = (failures: string[]) => {
    if (failures.length > 0) toast({ text: failures.join(" ; "), tone: "error" });
  };

  const choose = async () => {
    const paths = await gateway.chooseFiles();
    if (paths) await importPaths(paths);
  };

  const send = (file: File) =>
    new Promise<string | null>((done) => {
      const request = new XMLHttpRequest();
      const update = (progress: number) =>
        setUploads((all) => all.map((u) => (u.name === file.name ? { ...u, progress } : u)));
      request.upload.onprogress = (e) => update(e.loaded / e.total);
      request.onload = () => done(request.status === 200 ? null : `${file.name} : ${request.responseText}`);
      request.onerror = () => done(`${file.name} : envoi interrompu`);
      request.open("POST", urls.upload(contentId, file.name));
      request.send(file);
    });

  const drop = async (files: File[]) => {
    setUploads((all) => [...all, ...files.map((f) => ({ name: f.name, progress: 0 }))]);
    const failures: string[] = [];
    // L'un après l'autre : le disque est plus lent que la mémoire.
    for (const file of files) {
      const failure = await send(file);
      if (failure) failures.push(failure);
      setUploads((all) => all.filter((u) => u.name !== file.name));
    }
    report(failures);
  };

  const importPaths = (paths: string[]) =>
    gateway.importFiles(contentId, paths).then(report, (error) => report([String(error)]));
  const onFileDrag = useEffectEvent((event: DragDropEvent) => {
    // Un geste interne à l'application n'annonce aucun chemin.
    if (event.type === "enter") setOver(event.paths.length > 0);
    if (event.type === "leave" || event.type === "drop") setOver(false);
    if (event.type === "drop" && event.paths.length > 0) void importPaths(event.paths);
  });
  useEffect(() => {
    const stop = gateway.onFileDrag(onFileDrag);
    return () => void stop.then((off) => off());
  }, []);

  const fromOutside = (e: DragEvent) => e.dataTransfer.types.includes("Files");
  const dropZone = {
    onDragOver: (e: DragEvent) => {
      if (!fromOutside(e)) return;
      e.preventDefault();
      setOver(true);
    },
    onDragLeave: (e: DragEvent) => {
      if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setOver(false);
    },
    // En phase de capture : un fichier du système n'est jamais un geste interne.
    onDropCapture: (e: DragEvent) => {
      setOver(false);
      if (!fromOutside(e)) return;
      e.preventDefault();
      e.stopPropagation();
      void drop([...e.dataTransfer.files]);
    },
  };
  return { over, uploads, choose, dropZone };
}

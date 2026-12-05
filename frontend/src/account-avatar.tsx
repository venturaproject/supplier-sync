import { useEffect, useState } from "react";

type Props = {
  userId: string;
  displayName: string;
  src?: string;
  alt?: string;
};

function initials(displayName: string) {
  return displayName.trim().split(/\s+/).slice(0, 2).map((part) => part[0]?.toLocaleUpperCase() ?? "").join("");
}

export function AccountAvatar({ userId, displayName, src, alt = "" }: Props) {
  const [loadedSrc, setLoadedSrc] = useState<string>();
  const image = src || loadedSrc;

  useEffect(() => {
    if (src !== undefined) return;
    let objectUrl = "";
    let cancelled = false;
    void fetch("/api/v1/auth/avatar", { credentials: "same-origin" })
      .then(async (response) => response.ok ? response.blob() : null)
      .then((blob) => {
        if (!blob || cancelled) return;
        objectUrl = URL.createObjectURL(blob);
        setLoadedSrc(objectUrl);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
      setLoadedSrc(undefined);
    };
  }, [src, userId]);

  return <span className="bo-avatar bo-avatar-image">{image ? <img src={image} alt={alt} /> : initials(displayName)}</span>;
}

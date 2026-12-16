// App logo: the "W" artwork as is, on a transparent background, so it sits equally well on dark and light themes.
// The file is produced by `./Workflowice.sh app-icons` from assets/logo.png. The logo is wide, so size is set by height.
import logo from "../assets/logo.png";

export function AppLogo({ height = 20 }: { height?: number }) {
  return <img className="brand-mark" src={logo} height={height} style={{ height }} alt="" draggable={false} />;
}

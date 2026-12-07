// Derived by fid-address from [hosts], [[mounts]] and [apps] in fiducial.toml — do not edit.

type Assets = { fetch(request: Request): Promise<Response> };

export default {
  fetch(request: Request, env: { ASSETS: Assets }): Promise<Response> {
    return env.ASSETS.fetch(request);
  },
};

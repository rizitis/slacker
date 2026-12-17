```

git tag `slackerVERSION_betaX`

git tag `slacker-cliVERSION` 
git  tag `guiVERSION` 

git tag `flatpakVERSION` 

`git push origin --tags`

```

## GENERAL RELASES NOTE

From version 0.14.6
Every file comes with a minisign signature (.minisig2).

#### minisign (post-quantum, needs minisign 2.0 or later from SBo)

My public SLH-DSA key is `U0y84xSMkNdks+1lV7wi//V0p19KFUrDO++Fky4uUQP83e3aaRRVtNwP`
and is also published at:

- https://f003.backblazeb2.com/file/sbo-src/minisign2.pub
- https://raw.githubusercontent.com/rizitis/my-SLH-DSA/refs/heads/main/README.md
- https://forge.slackware.nl/rizitis/Various-patches-scripts/raw/branch/main/minisign2.pub
- https://codeberg.org/rizitis/my_minisign2_pub_key/raw/branch/main/minisign2.pub

#### Verify command example

```
minisign -Vm slacker-cli-0.14.6-source.tar.gz -P U0y84xSMkNdks+1lV7wi//V0p19KFUrDO++Fky4uUQP83e3aaRRVtNwP
```

Output will be something like:

```
Signature and comment signature verified
Trusted comment: r-tz: Wed Dec  9 22:03:14 EET 2026
```

> **Note**: the `slacker-cli-0.14.6-source.tar.gz.minisig2` file
> must be downloaded in the same directory next to `slacker-cli-0.14.6-source.tar.gz`

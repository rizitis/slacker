## GENERAL RELASES NOTE

Fom version 0.14.6 
Every file comes with a minisign signature (.minisig2). 

### minisign (post-quantum, needs minisign 2.0 or later from SBo)

My public SLH-DSA key is `U0y84xSMkNdks+1lV7wi//V0p19KFUrDO++Fky4uUQP83e3aaRRVtNwP` 
can be checked:  

- https://f003.backblazeb2.com/file/sbo-src/minisign2.pub
- https://raw.githubusercontent.com/rizitis/my-SLH-DSA/refs/heads/main/README.md
- https://forge.slackware.nl/rizitis/Various-patches-scripts/raw/branch/main/minisign2.pub
-  https://codeberg.org/rizitis/my_minisign2_pub_key/raw/branch/main/minisign2.pub



#### Verify command:

    minisign -Vm PACKAGE-NAME.tar.gz -P U0y84xSMkNdks+1lV7wi//V0p19KFUrDO++Fky4uUQP83e3aaRRVtNwP

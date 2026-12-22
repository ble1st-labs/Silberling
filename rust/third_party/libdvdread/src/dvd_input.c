/*
 * Copyright (C) 2002-2025 Samuel Hocevar <sam@zoy.org>,
 *                         Håkan Hjort <d95hjort@dtek.chalmers.se>
 *                         Jean-Baptiste Kempf <jb@videolan.org>
 *                         VideoLAN
 *
 * This file is part of libdvdread.
 *
 * libdvdread is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation; either version 2 of the License, or
 * (at your option) any later version.
 *
 * libdvdread is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License along
 * with libdvdread; if not, write to the Free Software Foundation, Inc.,
 * 51 Franklin Street, Fifth Floor, Boston, MA 02110-1301 USA.
 */

#include "config.h"
#include <stdio.h>                   /* fprintf */
#include <stdlib.h>                  /* free */
#include <string.h>                  /* strerror */
#include <errno.h>
#include <assert.h>

#if defined(_WIN32)
# include <winapifamily.h>
# if !WINAPI_FAMILY_PARTITION(WINAPI_PARTITION_DESKTOP)
#  if !defined(_WIN32_WINNT) || _WIN32_WINNT < 0x602
#   undef _WIN32_WINNT
#   define _WIN32_WINNT 0x602 /* LoadPackagedLibrary is Win8 APP Family */
#  endif
# endif
#endif

#ifdef _WIN32
#include <windows.h>
#endif

#include "dvdread/dvd_reader.h"      /* DVD_VIDEO_LB_LEN */
#include "dvd_input.h"
#include "logger.h"


/* The DVDinput handle, add stuff here for new input methods.
 * NOTE: All members of this structure must be initialized in dvd_input_New
 */
struct dvd_input_s {
  /* */
  void *priv;
  dvd_logger_cb *logcb;
  /* Current position as a block index, -1 after a failed read */
  int ipos;

  /* This variable keeps track of the current files stream_type,
   * and in turn determined the decryption method to use */
  /* DVD_A -> AOB */
  /* DVD_V -> VOB */
  /* DVD_VR -> VRO with cprm */
  dvd_type_t stream_type;

  int cpxm_ready;

  /* stream input */
  dvd_reader_stream_cb *stream_cb;
  /* file input */
  dvd_reader_filesystem_h *fs;
  void *file;
};

static dvd_input_t dvd_input_New(void *priv, dvd_logger_cb *logcb)
{
  dvd_input_t dev = calloc(1, sizeof(*dev));
  if(dev)
  {
      dev->priv = priv;
      dev->logcb = logcb;
      dev->ipos = 0;
      dev->stream_type = DVD_V;
      dev->cpxm_ready = 0;

      /* Initialize all inputs to safe defaults */
      dev->stream_cb = NULL;
      dev->fs = NULL;
      dev->file = NULL;
  }
  return dev;
}

static int file_seek(dvd_input_t dev, int blocks);
static int file_read(dvd_input_t dev, void *buffer, int blocks, int flags);
static int file_close(dvd_input_t dev);

/**
 * initialize and open a DVD (device or file or stream_cb)
 */
static dvd_input_t file_open(void *priv, dvd_logger_cb *logcb,
                             const char *target,
                             dvd_reader_stream_cb *stream_cb,
                             dvd_reader_filesystem_h *fs)
{
  dvd_input_t dev;

  /* Allocate the library structure */
  dev = dvd_input_New(priv, logcb);
  if(dev == NULL) {
    DVDReadLog(priv, logcb, DVD_LOGGER_LEVEL_ERROR, "Could not allocate memory.");
    return NULL;
  }

  /* Initialize with stream callback if it is specified */
  if (stream_cb) {
    if (!stream_cb->pf_read || !stream_cb->pf_seek) {
      DVDReadLog(priv, logcb, DVD_LOGGER_LEVEL_ERROR,
              "Stream callback provided but lacks of pf_read or pf_seek methods.");
      free(dev);
      return NULL;
    }
    dev->stream_cb = stream_cb;
    return dev;
  }

  /* Open the device */
  if(target == NULL) {
    free(dev);
    return NULL;
  }
  dev->fs = fs;
  dev->file = fs->file_open(fs, target);
  if(!dev->file) {
    char buf[256];
#if defined(HAVE_STRERROR_R)
    if(strerror_r(errno, buf, 256) != 0)
        *buf=0;
#elif defined(HAVE_STRERROR_S)
    if(strerror_s(buf, 256, errno) != 0)
        *buf=0;
#else
    *buf=0;
#endif
    DVDReadLog(priv, logcb, DVD_LOGGER_LEVEL_ERROR,
               "Could not open input: %s", buf);
    free(dev);
    return NULL;
  }

  return dev;
}

/**
 * seek into the device.
 */
static int file_seek(dvd_input_t dev, int blocks)
{
  off64_t pos = -1;

  if(dev->ipos == blocks)
  {
    /* We are already in position */
    return blocks;
  }

  if (dev->stream_cb) {
    /* Returns 0 on successful completion and -1 on error */
    pos = dev->stream_cb->pf_seek(dev->priv, blocks * (uint64_t)DVD_VIDEO_LB_LEN);

    if (!pos) {
      dev->ipos = blocks;
    }
  } else {
    /* Returns the offset from the start of the file or -1 on error */
    pos = dev->fs->file_seek(dev->file, (off64_t)blocks * (off64_t)DVD_VIDEO_LB_LEN, SEEK_SET);

    if (pos >= 0) {
      dev->ipos = (int)(pos / DVD_VIDEO_LB_LEN);
    }
  }

  if(pos < 0) {
    return pos;
  }

  return dev->ipos;
}

/**
 * set the block for the beginning of a new title (key).
 */
static int file_title(dvd_input_t dev UNUSED, int block UNUSED)
{
  return -1;
}

/**
 * read data from the device.
 */
static int file_read(dvd_input_t dev, void *buffer, int blocks,
                     int flags UNUSED)
{
  size_t len, bytes;
  int blocks_read;

  len = (size_t)blocks * DVD_VIDEO_LB_LEN;
  bytes = 0;
  blocks_read = 0;

  while(len > 0) {
    ssize_t ret = -1;

    /* Perform read based on the input type */
    if (dev->stream_cb) {
      /* Returns the number of bytes read or -1 on error */
      ret = dev->stream_cb->pf_read(dev->priv, ((char*)buffer) + bytes, len);
    } else {
      /* Returns the number of bytes read or -1 on error */
      ret = dev->fs->file_read(dev->file, ((char*)buffer) + bytes, len);
    }

    if(ret < 0) {
      /* One of the reads failed, too bad.  We won't even bother
       * returning the reads that went OK, and as in the POSIX spec
       * the file position is left unspecified after a failure. */
      dev->ipos = -1;
      return ret;
    }

    if(ret == 0) {
      /* Nothing more to read.  Return all of the whole blocks, if any,
       * and a last partial block padded with zeros.
       * Adjust the file position to the end of the returned blocks. */
      if(bytes % DVD_VIDEO_LB_LEN) {
        memset(((char*)buffer) + bytes, 0,
               DVD_VIDEO_LB_LEN - bytes % DVD_VIDEO_LB_LEN);
        blocks_read++;
      }
      ret = file_seek(dev, dev->ipos + blocks_read);
      if(ret < 0)
        return ret;

      return blocks_read;
    }

    len -= ret;
    bytes += ret;
    blocks_read = (int)(bytes / DVD_VIDEO_LB_LEN);
  }

  dev->ipos += blocks_read;
  return blocks;
}

/**
 * close the DVD device and clean up.
 */
static int file_close(dvd_input_t dev)
{
  int ret = 0;

  /* close file if it was open */

  if (dev->file) {
    ret = dev->fs->file_close(dev->file);
  }

  free(dev);

  return ret;
}

dvd_input_t dvdinput_open_file(void *priv, dvd_logger_cb *logcb,
                               const char *target, dvd_reader_filesystem_h *fs)
{
  return file_open(priv, logcb, target, NULL, fs);
}

/**
 * Setup read functions for minimal DVD access.
 */
int dvdinput_setup(dvd_reader_t *priv, dvd_logger_cb *logcb, dvd_type_t dvda_flag)
{
  /* Silberling local patch: always use the builtin (plain file/stream) input. */
  (void)dvda_flag;
  dvdinput_setup_builtin(priv, logcb);
  return 0;
}

/**
 * Setup read functions with the builtin libdvdread implementation (minimal DVD access without css).
 */
void dvdinput_setup_builtin(dvd_reader_t *priv, dvd_logger_cb *logcb)
{
    DVDReadLog(priv->priv, logcb, DVD_LOGGER_LEVEL_INFO,
               "Setting up builtin libdvdread implementation");

    priv->dvdinput_open  = file_open;
    priv->dvdinput_close = file_close;
    priv->dvdinput_seek  = file_seek;
    priv->dvdinput_title = file_title;
    priv->dvdinput_read  = file_read;
    priv->dvdinput_init  = NULL;
}

/* change the stream type, this will set the decryption method */
void dvdinput_set_stream(dvd_input_t dev, dvd_type_t decryption_type)
{
    dev->stream_type = decryption_type;
}
